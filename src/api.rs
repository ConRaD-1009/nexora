//! 定义 HTTP 接口共享的实例状态、错误响应及请求校验工具。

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
/// 由路由和后台任务共享的实例状态。克隆时复用连接池、密钥和并发控制对象。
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

/// 可安全返回给客户端的 HTTP 状态与消息，不直接传播底层错误正文。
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
/// 生成 32 字节随机值，并编码为可安全放入 URL 或 Cookie 的十六进制文本。
pub fn token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}
/// 生成令牌的 SHA-256 摘要，便于在数据库中查找而不保存原始令牌。
pub fn digest(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// 对相关写操作校验浏览器 Origin。此校验不替代会话和角色鉴权。
pub fn same_origin(app: &App, headers: &HeaderMap) -> Result<()> {
    if headers.get("origin").and_then(|h| h.to_str().ok()) != Some(app.origin.as_str()) {
        return Err(Error(StatusCode::FORBIDDEN, "请求来源不匹配"));
    }
    Ok(())
}
