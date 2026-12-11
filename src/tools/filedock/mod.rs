//! 管理文件树、流式上传、对象存储和分发，将管理员写操作与普通成员读取区分开。

use crate::db;
use crate::{
    account::{admin, user},
    api::*,
};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
};

use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

const MIB: i64 = 1024 * 1024;
pub const LIMIT_MIB: i64 = 128;
const LIMIT: i64 = LIMIT_MIB * MIB;
pub const MAX_QUOTA_MIB: i64 = 1_048_576;

pub struct Storage {
    pub used: i64,
    pub quota_mib: i64,
    pub public_enabled: bool,
}

/// 统计已提交的文件容量，不将正在上传的预留空间计入已用容量。
pub async fn storage<'e>(exec: impl Into<db::Executor<'e>>) -> Result<Storage> {
    let (used, quota_mib, public_enabled) = db::query_as(
        "SELECT (SELECT CAST(COALESCE(SUM(bytes),0) AS SIGNED) FROM files),
        quota_mib,public_enabled FROM file_settings WHERE id=1",
    )
    .fetch_one(exec)
    .await?;
    Ok(Storage {
        used,
        quota_mib,
        public_enabled,
    })
}

pub async fn update_storage(
    tx: &mut db::Transaction,
    quota_mib: i64,
    public_enabled: bool,
) -> Result<()> {
    if !(1..=MAX_QUOTA_MIB).contains(&quota_mib) {
        return Err(bad("文件库配额须为 1 至 1048576 MiB"));
    }
    if storage(&mut *tx).await?.used > quota_mib * MIB {
        return Err(Error(StatusCode::CONFLICT, "配额不能低于文件库已用空间"));
    }
    db::query("UPDATE file_settings SET quota_mib=?,public_enabled=? WHERE id=1")
        .bind(quota_mib)
        .bind(public_enabled)
        .execute(tx)
        .await?;
    Ok(())
}

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/files", get(list).post(directory))
        .route("/api/files/readable", get(readable))
        .route("/api/files/upload", post(upload))
        .route("/api/files/capacity", get(capacity_detail))
        .route("/api/files/settings", post(settings))
        .route("/api/files/{id}", get(download).patch(edit).delete(remove))
        .route("/api/public/files/{id}", get(public_info))
        .route("/public/files/{id}", get(public))
}
/// 启动时清理遗留的上传暂存文件和数据库未引用的文件对象。
pub async fn clean(app: &App) -> std::io::Result<()> {
    use std::io::Error;
    let staging = app.objects.join("staging");
    tokio::fs::create_dir_all(&staging).await?;
    let mut pending = tokio::fs::read_dir(staging).await?;
    while let Some(entry) = pending.next_entry().await? {
        if entry.file_type().await?.is_file()
            && entry.path().extension().is_some_and(|ext| ext == "part")
        {
            tokio::fs::remove_file(entry.path()).await?;
        }
    }
    let mut entries = tokio::fs::read_dir(&app.objects).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !entry.file_type().await?.is_file() {
            continue;
        }
        if name.ends_with(".part")
            || valid_id(name)
                && !db::query_scalar::<bool>(
                    "SELECT EXISTS(SELECT 1 FROM files WHERE id=? AND directory=0)",
                )
                .bind(name)
                .fetch_one(&app.db)
                .await
                .map_err(Error::other)?
        {
            tokio::fs::remove_file(entry.path()).await?;
        }
    }
    Ok(())
}
fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
// 文件名作为元数据处理，不用作磁盘对象路径，并拒绝路径分隔符。
fn filename(name: &str) -> Result<&str> {
    if name.is_empty()
        || name.len() > 255
        || [".", ".."].contains(&name)
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(bad("文件名称无效"));
    }
    Ok(name)
}
#[derive(Serialize, sqlx::FromRow)]
struct Entry {
    id: String,
    parent: Option<String>,
    name: String,
    directory: bool,
    bytes: i64,
    published: bool,
}
db::mysql_rows::mysql_record!(Entry {
    id,
    parent,
    name,
    directory,
    bytes,
    published
});

#[derive(Deserialize)]
struct Folder {
    parent: Option<String>,
}
#[derive(Deserialize)]
struct New {
    parent: Option<String>,
    name: String,
}
async fn parent(app: &App, id: Option<&str>) -> Result<()> {
    if let Some(id) = id
        && !db::query_scalar::<bool>(
            "SELECT EXISTS(SELECT 1 FROM files WHERE id=? AND directory=1)",
        )
        .bind(id)
        .fetch_one(&app.db)
        .await?
    {
        return Err(missing());
    }
    Ok(())
}
async fn list(State(a): State<App>, h: HeaderMap, Query(q): Query<Folder>) -> Result<Json<Value>> {
    admin(&a, &h).await?;
    parent(&a, q.parent.as_deref()).await?;
    let entries: Vec<Entry> = db::rows_dialect(
        "SELECT * FROM files WHERE parent IS ? ORDER BY directory DESC,name",
        "SELECT * FROM files WHERE parent <=> ? ORDER BY directory DESC,name",
    )
    .bind(&q.parent)
    .fetch_all(&a.db)
    .await?;
    let folders: Vec<Entry> = db::query_as("SELECT * FROM files WHERE directory=1 ORDER BY name")
        .fetch_all(&a.db)
        .await?;
    let capacity = capacity(&a).await?;
    let enabled: bool = db::query_scalar("SELECT public_enabled FROM file_settings WHERE id=1")
        .fetch_one(&a.db)
        .await?;
    Ok(Json(
        json!({"entries":entries,"folders":folders,"used":capacity.used,"pending":capacity.pending,
        "quota":capacity.quota,"limit":capacity.limit,"public_enabled":enabled}),
    ))
}
// 成员只读取实际可分发文件的名称、大小和标识，不返回原目录路径。
async fn readable(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    user(&a, &h).await?;
    let files: Vec<(String, String, i64)> = db::query_as(
        "SELECT id,name,bytes FROM files
         WHERE directory=0 AND published=1
           AND (SELECT public_enabled FROM file_settings WHERE id=1)=1
         ORDER BY name,id",
    )
    .fetch_all(&a.db)
    .await?;
    Ok(Json(json!(
        files
            .into_iter()
            .map(|(id, name, bytes)| { json!({"id":id,"name":name,"bytes":bytes}) })
            .collect::<Vec<_>>()
    )))
}

#[derive(Serialize)]
struct Capacity {
    used: i64,
    pending: i64,
    quota: i64,
    limit: i64,
}
async fn capacity(a: &App) -> Result<Capacity> {
    let pending = a.pending_upload.load(Ordering::Relaxed);
    let storage = storage(&a.db).await?;
    Ok(Capacity {
        used: storage.used,
        pending,
        quota: storage.quota_mib * MIB,
        limit: LIMIT,
    })
}
async fn capacity_detail(State(a): State<App>, h: HeaderMap) -> Result<Json<Capacity>> {
    admin(&a, &h).await?;
    Ok(Json(capacity(&a).await?))
}
async fn directory(State(a): State<App>, h: HeaderMap, Json(q): Json<New>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _lock = a.file_lock.lock().await;
    parent(&a, q.parent.as_deref()).await?;
    let id = token();
    db::query("INSERT INTO files(id,parent,name,directory) VALUES (?,?,?,1)")
        .bind(&id)
        .bind(q.parent)
        .bind(filename(&q.name)?)
        .execute(&a.db)
        .await?;
    Ok(Json(json!({"id":id})))
}
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
// 只有持有文件锁的上传任务可以更新占用量，结束时自动释放，包括超时和取消。
struct Reservation(Arc<AtomicI64>);
impl Drop for Reservation {
    fn drop(&mut self) {
        self.0.store(0, Ordering::Relaxed);
    }
}

async fn upload(
    State(a): State<App>,
    h: HeaderMap,
    Query(q): Query<New>,
    body: Body,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    filename(&q.name)?;
    let guard = a.file_lock.clone().lock_owned().await;
    parent(&a, q.parent.as_deref()).await?;
    let storage = storage(&a.db).await?;
    let allowance = LIMIT.min(storage.quota_mib * MIB - storage.used);
    let id = token();
    let content_length = h
        .get(header::CONTENT_LENGTH)
        .and_then(|n| n.to_str().ok())
        .and_then(|n| n.parse::<u64>().ok());
    if content_length.is_some_and(|n| n > LIMIT as u64) {
        return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "超过单文件上限"));
    }
    if content_length.is_some_and(|n| n > allowance.max(0) as u64) {
        return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "文件库剩余容量不足"));
    }
    let reserved = Reservation(a.pending_upload.clone());
    reserved
        .0
        .store(content_length.unwrap_or(0) as i64, Ordering::Relaxed);
    let path = a.objects.join("staging").join(format!("{id}.part"));
    let mut file = tokio::fs::File::from_std(std::fs::File::create_new(&path)?);
    let stage = Staging(path);
    let size = tokio::time::timeout(std::time::Duration::from_secs(300), async {
        let mut size = 0;
        let mut body = body;
        use axum::body::HttpBody;
        while let Some(frame) =
            std::future::poll_fn(|cx| std::pin::Pin::new(&mut body).poll_frame(cx)).await
        {
            if let Ok(bytes) = frame.map_err(|_| bad("上传已中断"))?.into_data() {
                size += bytes.len() as i64;
                if size > LIMIT {
                    return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "超过单文件上限"));
                }
                if size > allowance {
                    return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "文件库剩余容量不足"));
                }
                reserved.0.fetch_max(size, Ordering::Relaxed);
                file.write_all(&bytes).await?;
            }
        }
        file.sync_all().await?;
        Ok(size)
    })
    .await
    .map_err(|_| Error(StatusCode::REQUEST_TIMEOUT, "上传超时"))??;
    drop(file);
    // 文件接收完毕后独立完成落盘和数据库提交，即使客户端在等待响应时断开。
    tokio::spawn(async move {
        let _guard = guard;
        let _reserved = reserved;
        commit_upload(a, q, id, stage, size).await
    })
    .await
    .map_err(|_| internal())?
}

// 同名文件依靠数据库约束检查。若事务提交失败，移除已移动的对象。
async fn commit_upload(
    a: App,
    q: New,
    id: String,
    stage: Staging,
    size: i64,
) -> Result<Json<Value>> {
    let mut tx = a.db.write().await?;
    db::query("INSERT INTO files(id,parent,name,directory,bytes) VALUES (?,?,?,0,?)")
        .bind(&id)
        .bind(&q.parent)
        .bind(&q.name)
        .bind(size)
        .execute(&mut tx)
        .await?;
    crate::notifications::enqueue(&mut tx, crate::notifications::Event::FileSaved, &id).await;
    let object = a.objects.join(&id);
    tokio::fs::rename(&stage.0, &object).await?;
    if let Err(error) = tx.commit().await {
        let _ = tokio::fs::remove_file(object).await;
        return Err(error.into());
    }
    Ok(Json(json!({"id":id,"bytes":size})))
}
#[derive(Deserialize)]
struct Edit {
    name: String,
    parent: Option<String>,
    published: Option<bool>,
}
async fn edit(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(q): Json<Edit>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _lock = a.file_lock.lock().await;
    parent(&a, q.parent.as_deref()).await?;
    if let Some(target)=&q.parent && db::query_scalar::<bool>("WITH RECURSIVE descendants(id) AS (SELECT id FROM files WHERE id=? UNION ALL SELECT f.id FROM files f JOIN descendants d ON d.id=f.parent) SELECT EXISTS(SELECT 1 FROM descendants WHERE id=?)").bind(&id).bind(target).fetch_one(&a.db).await? {
        return Err(bad("不能移动到自身或其子目录"));
    }
    if q.published == Some(true)
        && !db::query_scalar::<bool>("SELECT public_enabled FROM file_settings WHERE id=1")
            .fetch_one(&a.db)
            .await?
    {
        return Err(bad("请先开启公开分发"));
    }
    if db::query("UPDATE files SET name=?,parent=?,published=CASE WHEN directory=0 THEN coalesce(?,published) ELSE 0 END WHERE id=?").bind(filename(&q.name)?).bind(q.parent).bind(q.published).bind(id).execute(&a.db).await?.rows_affected()!=1 {return Err(missing());}
    Ok(done())
}
async fn remove(State(a): State<App>, h: HeaderMap, Path(id): Path<String>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _lock = a.file_lock.lock().await;
    let mut tx = a.db.write().await?;
    let ids:Vec<(String,bool)>=db::query_as("WITH RECURSIVE subtree(id,directory,depth) AS (SELECT id,directory,0 FROM files WHERE id=? UNION ALL SELECT f.id,f.directory,s.depth+1 FROM files f JOIN subtree s ON f.parent=s.id) SELECT id,directory FROM subtree ORDER BY depth DESC").bind(&id).fetch_all(&mut tx).await?;
    if ids.is_empty() {
        return Err(missing());
    }
    // InnoDB 会逐条校验父目录外键，因此按深度从子文件向上删除。
    for (id, _) in &ids {
        db::query("DELETE FROM files WHERE id=?")
            .bind(id)
            .execute(&mut tx)
            .await?;
    }
    tx.commit().await?;
    for (id, dir) in ids {
        if !dir && tokio::fs::remove_file(a.objects.join(id)).await.is_err() {
            tracing::warn!("File cleanup deferred until restart");
        }
    }
    Ok(done())
}
#[derive(Deserialize)]
struct Settings {
    public_enabled: bool,
}
async fn settings(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<Settings>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _lock = a.file_lock.lock().await;
    db::query("UPDATE file_settings SET public_enabled=? WHERE id=1")
        .bind(q.public_enabled)
        .execute(&a.db)
        .await?;
    Ok(done())
}
async fn download(State(a): State<App>, h: HeaderMap, Path(id): Path<String>) -> Result<Response> {
    let (_, _, role) = user(&a, &h).await?;
    stream(a, id, role != "admin").await
}
async fn public(State(a): State<App>, Path(id): Path<String>) -> Result<Response> {
    stream(a, id, true).await
}
// 公开直链和成员下载依据同一可见性条件，不能凭对象 ID 读取未公开文件。
async fn file_info(a: &App, id: &str, public: bool) -> Result<(String, i64)> {
    if !valid_id(id) {
        return Err(missing());
    }
    db::query_as("SELECT name,bytes FROM files WHERE id=? AND directory=0 AND (NOT ? OR (published=1 AND (SELECT public_enabled FROM file_settings WHERE id=1)=1))").bind(id).bind(public).fetch_optional(&a.db).await?.ok_or_else(missing)
}
async fn public_info(State(a): State<App>, Path(id): Path<String>) -> Result<Json<Value>> {
    let (name, size) = file_info(&a, &id, true).await?;
    if !tokio::fs::metadata(a.objects.join(&id))
        .await
        .is_ok_and(|value| value.is_file())
    {
        return Err(missing());
    }
    Ok(Json(json!({"name":name,"bytes":size})))
}
async fn stream(a: App, id: String, public: bool) -> Result<Response> {
    let (name, size) = file_info(&a, &id, public).await?;
    let opened = tokio::fs::File::open(a.objects.join(id)).await;
    let file = if public {
        opened.map_err(|_| missing())?
    } else {
        opened?
    };
    let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let mut h = HeaderMap::new();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{encoded}"))
            .map_err(|_| internal())?,
    );
    h.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&size.to_string()).map_err(|_| internal())?,
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    Ok((h, Body::from_stream(ReaderStream::new(file))).into_response())
}
