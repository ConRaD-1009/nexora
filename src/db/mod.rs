mod mysql;
pub(crate) mod mysql_rows;
mod query;

pub use query::{Executor, query, query_as, query_dialect, query_scalar, rows_dialect};

use sqlx::{
    ConnectOptions, MySqlPool, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::{env, io, path::Path, time::Duration};

static SQLITE_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
const SQLITE_FILE: &str = "nexora.sqlite3";
const MYSQL_MARKER: &str = "mysql-storage-id";

#[derive(Clone)]
pub enum Pool {
    Sqlite(SqlitePool),
    MySql(MySqlPool),
}

pub enum Transaction {
    Sqlite(sqlx::Transaction<'static, sqlx::Sqlite>),
    MySql(sqlx::Transaction<'static, sqlx::MySql>),
}

impl Pool {
    pub async fn open(
        data_dir: &Path,
    ) -> Result<(Self, Option<mysql::Lease>), Box<dyn std::error::Error>> {
        match env::var("NEXORA_DATABASE_URL") {
            Ok(url) => {
                if data_dir.join(SQLITE_FILE).try_exists()? {
                    return Err(io::Error::other("MySQL requires a separate data directory from an existing SQLite installation").into());
                }
                let (pool, lease) = mysql::open(&url, data_dir).await?;
                Ok((Self::MySql(pool), Some(lease)))
            }
            Err(env::VarError::NotPresent) => {
                if data_dir.join(MYSQL_MARKER).try_exists()? {
                    return Err(io::Error::other(
                        "This data directory belongs to MySQL. Set NEXORA_DATABASE_URL",
                    )
                    .into());
                }
                if !data_dir.join(SQLITE_FILE).try_exists()? && storage_in_use(data_dir)? {
                    return Err(io::Error::other(
                        "SQLite database is missing from a populated Nexora data directory",
                    )
                    .into());
                }
                let pool = SqlitePoolOptions::new()
                    .connect_with(
                        SqliteConnectOptions::new()
                            .filename(data_dir.join(SQLITE_FILE))
                            .create_if_missing(true)
                            .busy_timeout(Duration::from_secs(5))
                            .journal_mode(SqliteJournalMode::Wal)
                            .disable_statement_logging(),
                    )
                    .await?;
                SQLITE_MIGRATOR.run(&pool).await?;
                Ok((Self::Sqlite(pool), None))
            }
            Err(_) => Err(io::Error::other("NEXORA_DATABASE_URL must be valid UTF-8").into()),
        }
    }

    /// Consistent snapshot for operations involving several reads.
    pub async fn read(&self) -> sqlx::Result<Transaction> {
        Ok(match self {
            Self::Sqlite(pool) => Transaction::Sqlite(pool.begin().await?),
            Self::MySql(pool) => Transaction::MySql(pool.begin().await?),
        })
    }

    /// Serialize writes and read/modify/write operations alike. MySQL locks the
    /// instance row before any snapshot reads instead of using SQLite's BEGIN IMMEDIATE.
    pub async fn write(&self) -> sqlx::Result<Transaction> {
        Ok(match self {
            Self::Sqlite(pool) => Transaction::Sqlite(pool.begin_with("BEGIN IMMEDIATE").await?),
            Self::MySql(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query_scalar::<_, i64>("SELECT id FROM instance WHERE id=1 FOR UPDATE")
                    .fetch_one(&mut *tx)
                    .await?;
                Transaction::MySql(tx)
            }
        })
    }

    pub async fn close(&self) {
        match self {
            Self::Sqlite(pool) => pool.close().await,
            Self::MySql(pool) => pool.close().await,
        }
    }
}
impl Transaction {
    pub async fn commit(self) -> sqlx::Result<()> {
        match self {
            Self::Sqlite(tx) => tx.commit().await,
            Self::MySql(tx) => tx.commit().await,
        }
    }
}

fn storage_in_use(dir: &Path) -> io::Result<bool> {
    if dir.join("instance.key").try_exists()? {
        return Ok(true);
    }
    match std::fs::read_dir(dir.join("objects")) {
        Ok(mut entries) => Ok(entries.next().transpose()?.is_some()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Keep expiry, retry, and JWT times on the service's clock even with a remote database.
pub fn now() -> i64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs() as i64
}
