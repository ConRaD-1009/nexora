//! 统一 SQLite 与 MySQL 的连接和事务，保持业务层的数据一致性约束。

mod mysql;
pub(crate) mod mysql_rows;
mod query;

pub use query::{Executor, query, query_as, query_dialect, query_scalar, rows_dialect};

use sqlx::{
    ConnectOptions, MySqlPool, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::{env, io, path::Path, time::Duration};

static SQLITE_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations/sqlite");
const SQLITE_FILE: &str = "nexora.sqlite3";
const MYSQL_MARKER: &str = "mysql-storage-id";

#[derive(Clone)]
/// 当前实例选定的数据库后端，连接失败时不会在两个后端之间静默切换。
pub enum Pool {
    Sqlite(SqlitePool),
    MySql(MySqlPool),
}

/// 保存真实 SQLx 事务，使后续查询始终走事务所属的连接。
pub enum Transaction {
    Sqlite(sqlx::Transaction<'static, sqlx::Sqlite>),
    MySql(sqlx::Transaction<'static, sqlx::MySql>),
}

impl Pool {
    /// 初始化配置指定的后端，并在服务开始处理请求前运行对应的迁移。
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

    /// 在同一只读事务中查询，避免关联数据来自不同快照。
    pub async fn read(&self) -> sqlx::Result<Transaction> {
        Ok(match self {
            Self::Sqlite(pool) => Transaction::Sqlite(pool.begin().await?),
            Self::MySql(pool) => Transaction::MySql(pool.begin().await?),
        })
    }

    /// 串行处理写入及读取后更新。SQLite 使用立即事务；MySQL 在读取快照前锁定实例行。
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

// 主密钥或对象文件表明目录曾在使用，数据库缺失时不能把它当作全新安装。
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

/// 使用服务端时钟计算过期、重试及 JWT 时间，不依赖远程数据库时钟。
pub fn now() -> i64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs() as i64
}
