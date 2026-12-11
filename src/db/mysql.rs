//! 建立 MySQL 连接池，维护数据库独占租约以及数据库与本地数据目录的绑定。

use super::{MYSQL_MARKER, mysql_rows::Field};
use sqlx::{
    ConnectOptions, Connection, MySqlConnection, MySqlPool,
    mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode},
};
use std::{io, path::Path, sync::Arc, time::Duration};
use tokio::sync::Mutex;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations/mysql");
const LOCK_NAME: &str = "CONCAT('nexora:', SHA2(DATABASE(),224))";

#[derive(Clone)]
/// 用独立连接持有 MySQL 命名锁，连接断开时服务器会释放锁。
pub struct Lease(Arc<Mutex<MySqlConnection>>);

impl Lease {
    /// 定期确认独占锁仍属于该连接；无法确认时让服务停止接收新请求。
    pub async fn lost(self) {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let mut cx = self.0.lock().await;
            let statement = format!("SELECT IS_USED_LOCK({LOCK_NAME})=CONNECTION_ID()");
            let present = tokio::time::timeout(
                Duration::from_secs(5),
                sqlx::query_scalar::<_, Option<bool>>(&statement).fetch_one(&mut *cx),
            )
            .await;
            if !matches!(present, Ok(Ok(Some(true)))) {
                return;
            }
        }
    }
}

pub async fn open(
    raw: &str,
    data_dir: &Path,
) -> Result<(MySqlPool, Lease), Box<dyn std::error::Error>> {
    let url = url::Url::parse(raw).map_err(|_| io::Error::other("Invalid NEXORA_DATABASE_URL"))?;
    if url.scheme() != "mysql" {
        return Err(io::Error::other("NEXORA_DATABASE_URL must be a mysql:// URL").into());
    }
    let mut options: MySqlConnectOptions = raw
        .parse()
        .map_err(|_| io::Error::other("Invalid MySQL connection options in NEXORA_DATABASE_URL"))?;
    if options.get_database().is_none_or(str::is_empty) {
        return Err(
            io::Error::other("NEXORA_DATABASE_URL must name an existing MySQL database").into(),
        );
    }
    // 未显式配置 TLS 模式时，同时校验数据库证书和主机名。
    if !url
        .query_pairs()
        .any(|(k, _)| matches!(k.as_ref(), "ssl-mode" | "sslmode"))
    {
        options = options.ssl_mode(MySqlSslMode::VerifyIdentity);
    }
    let options = options.disable_statement_logging();
    let mut cx = tokio::time::timeout(
        Duration::from_secs(10),
        MySqlConnection::connect_with(&options),
    )
    .await
    .map_err(|_| io::Error::other("Timed out connecting to MySQL"))?
    .map_err(|e| db_error("Cannot connect to MySQL", &e))?;
    let version: String = sqlx::query_scalar("SELECT VERSION()")
        .fetch_one(&mut cx)
        .await
        .map_err(|e| db_error("Cannot read MySQL version", &e))?;
    let supported = !version.to_ascii_lowercase().contains("mariadb")
        && version
            .strip_prefix("8.0.")
            .and_then(|s| s.split(['-', '+']).next())
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|patch| patch >= 17);
    if !supported {
        return Err(
            io::Error::other("Nexora requires MySQL 8.0.17 or later in the 8.0 series").into(),
        );
    }
    let statement = format!("SELECT GET_LOCK({LOCK_NAME},0)");
    let acquired: Option<i64> = sqlx::query_scalar(&statement)
        .fetch_one(&mut cx)
        .await
        .map_err(|e| db_error("Cannot acquire MySQL instance lock", &e))?;
    if acquired != Some(1) {
        return Err(
            io::Error::other("Another Nexora service already uses this MySQL database").into(),
        );
    }
    let pool = MySqlPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await
        .map_err(|e| db_error("Cannot open MySQL connection pool", &e))?;
    MIGRATOR.run(&pool).await?;
    bind_storage(&pool, data_dir).await?;
    Ok((pool, Lease(Arc::new(Mutex::new(cx)))))
}

fn db_error(context: &str, e: &sqlx::Error) -> io::Error {
    // 只保留操作语境和 SQLSTATE，不回显连接串、用户名或可能含凭据的诊断信息。
    let code = e
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code);
    io::Error::other(match code {
        Some(code) => format!("{context} (SQLSTATE {code})"),
        None => context.to_owned(),
    })
}

// 对照数据库与本地的绑定标识，避免用错误的数据目录读取对象或解密凭据。
async fn bind_storage(pool: &MySqlPool, dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let marker = dir.join(MYSQL_MARKER);
    let id = match std::fs::read_to_string(&marker) {
        Ok(id) if id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()) => Some(id),
        Ok(_) => return Err(io::Error::other("Invalid MySQL data directory marker").into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let bound: Option<String> = sqlx::query("SELECT storage_id FROM instance WHERE id=1")
        .try_map(|row| Field::field(&row, 0))
        .fetch_one(pool)
        .await?;
    if let Some(bound) = bound {
        if id.as_deref() != Some(bound.as_str()) {
            return Err(
                io::Error::other("MySQL database and local data directory do not match").into(),
            );
        }
        return Ok(());
    }
    if super::storage_in_use(dir)? {
        return Err(io::Error::other(
            "An uninitialized MySQL database requires a fresh Nexora data directory",
        )
        .into());
    }
    let id = match id {
        Some(id) => id,
        None => {
            let id = crate::api::token();
            let temp = dir.join("mysql-storage-id.tmp");
            // 主进程已持有本地实例锁，可以清理上次中断留下的临时标记。
            if temp.try_exists()? {
                std::fs::remove_file(&temp)?;
            }
            let mut settings = std::fs::OpenOptions::new();
            settings.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                settings.mode(0o600);
            }
            use std::io::Write;
            let mut file = settings.open(&temp)?;
            file.write_all(id.as_bytes())?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(temp, marker)?;
            id
        }
    };
    let updated = sqlx::query("UPDATE instance SET storage_id=? WHERE id=1 AND storage_id IS NULL")
        .bind(id)
        .execute(pool)
        .await?;
    if updated.rows_affected() != 1 {
        return Err(io::Error::other("MySQL database is already bound").into());
    }
    Ok(())
}
