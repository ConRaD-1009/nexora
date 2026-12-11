use crate::db::Pool;
use axum::{
    Json,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use rand::{RngCore, rngs::OsRng};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone)]
pub struct App {
    pub db: Pool,
    pub origin: String,
    pub listen_addr: String,
    pub data_dir: PathBuf,
    pub web_dir: PathBuf,
    pub secure: bool,
    pub objects: PathBuf,
    pub setup_file: PathBuf,
    pub gitea_base: Option<url::Url>,
    pub upgrade_lock: Arc<tokio::sync::Mutex<()>>,
    pub file_lock: Arc<tokio::sync::Mutex<()>>,
    pub pending_upload: Arc<std::sync::atomic::AtomicI64>,
    pub key: Arc<aes_gcm::Aes256Gcm>,
    pub authdock: Arc<crate::tools::authdock::keys::Keys>,
    pub passkeys: Arc<crate::account::passkeys::Passkeys>,
}

pub struct Error(pub StatusCode, pub &'static str);
pub type Result<T> = std::result::Result<T, Error>;

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|db| db.is_unique_violation())
        {
            return Self(StatusCode::CONFLICT, "此名称或记录已存在");
        }
        tracing::warn!("Database operation failed");
        internal()
    }
}
impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        internal()
    }
}

pub fn bad(message: &'static str) -> Error {
    Error(StatusCode::BAD_REQUEST, message)
}
pub fn denied() -> Error {
    Error(StatusCode::UNAUTHORIZED, "请登录或检查凭据")
}
pub fn missing() -> Error {
    Error(StatusCode::NOT_FOUND, "记录不存在")
}
pub fn internal() -> Error {
    Error(StatusCode::INTERNAL_SERVER_ERROR, "操作失败")
}
pub fn done() -> Json<serde_json::Value> {
    Json(json!({"ok":true}))
}
pub fn token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}
pub fn digest(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn same_origin(app: &App, headers: &HeaderMap) -> Result<()> {
    if headers.get("origin").and_then(|h| h.to_str().ok()) != Some(app.origin.as_str()) {
        return Err(Error(StatusCode::FORBIDDEN, "请求来源不匹配"));
    }
    Ok(())
}
