//! 管理升级配置和检查计划，协调仓库升级、手动上传和后台检查。

mod package;
mod provider;

use crate::{account::admin, api::*, db};
use aes_gcm::Aes256Gcm;
use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, io, time::Duration};
use url::Url;

const GITEA_CONTEXT: &str = "nexora-upgrade-gitea-origin";

// 绑定托管平台、仓库和 Gitea 来源，防止更换地址后继续使用旧访问令牌。
fn token_context(provider: &str, owner: &str, repo: &str, base: Option<&Url>) -> String {
    let gitea_base = if provider == "gitea" {
        base.map_or("", Url::as_str)
    } else {
        ""
    };
    format!("nexora-upgrade-token:{provider}:{gitea_base}:{owner}:{repo}")
}

/// 省略变量时复用已保存的可信地址，显式提供空值时撤销配置。
pub async fn configure_gitea(pool: &db::Pool, key: &Aes256Gcm) -> io::Result<Option<Url>> {
    let (sealed, provider, owner, repo, token): (
        Option<String>,
        String,
        String,
        String,
        Option<String>,
    ) = db::query_as(
        "SELECT gitea_base,provider,owner,repository,credential FROM upgrade_settings WHERE id=1",
    )
    .fetch_one(pool)
    .await
    .map_err(io::Error::other)?;
    let saved = sealed
        .as_deref()
        .map(|sealed| {
            crate::secrets::open(key, GITEA_CONTEXT, sealed)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|value| provider::gitea_base(&value))
                .ok_or_else(|| io::Error::other("Cannot read the saved Gitea upgrade origin"))
        })
        .transpose();
    let configured = match env::var("NEXORA_UPDATE_GITEA_BASE") {
        Err(env::VarError::NotPresent) => return saved,
        Err(err) => return Err(io::Error::other(err)),
        Ok(value) if value.is_empty() => None,
        Ok(value) => Some(provider::gitea_base(&value).ok_or_else(|| {
            io::Error::other("NEXORA_UPDATE_GITEA_BASE must be a valid HTTPS base URL")
        })?),
    };
    if saved.as_ref().is_ok_and(|value| value == &configured)
        && (configured.is_some() || provider != "gitea" || token.is_none())
    {
        return Ok(configured);
    }

    // 旧实例已将令牌与规范化地址绑定，但未单独持久化地址。仅在新地址能解开原令牌时保留它。
    let keep_token = sealed.is_none()
        && configured.is_some()
        && token.as_deref().is_some_and(|value| {
            crate::secrets::open(
                key,
                &token_context(&provider, &owner, &repo, configured.as_ref()),
                value,
            )
            .is_ok()
        });
    let persisted = configured
        .as_ref()
        .map(|base| {
            crate::secrets::seal(key, GITEA_CONTEXT, base.as_str().as_bytes())
                .map_err(|_| io::Error::other("Cannot protect the Gitea upgrade origin"))
        })
        .transpose()?;
    db::query(
        "UPDATE upgrade_settings SET gitea_base=?,
        credential=CASE WHEN provider='gitea' AND ? THEN NULL ELSE credential END,
        checked_at=CASE WHEN provider='gitea' THEN NULL ELSE checked_at END,
        check_status=CASE WHEN provider='gitea' THEN NULL ELSE check_status END,
        latest_version=CASE WHEN provider='gitea' THEN NULL ELSE latest_version END WHERE id=1",
    )
    .bind(persisted)
    .bind(!keep_token)
    .execute(pool)
    .await
    .map_err(io::Error::other)?;
    Ok(configured)
}

pub fn routes() -> Router<App> {
    Router::new()
        .route("/upgrade", get(status).put(save))
        .route("/upgrade/check", post(check))
        .route("/upgrade/install", post(install))
        .route("/upgrade/upload", post(upload))
}

#[derive(sqlx::FromRow)]
struct Stored {
    provider: String,
    owner: String,
    repository: String,
    credential: Option<String>,
    check_hours: i64,
    auto_check: bool,
    auto_install: bool,
    checked_at: Option<i64>,
    check_status: Option<String>,
    latest_version: Option<String>,
}

db::mysql_rows::mysql_record!(Stored {
    provider,
    owner,
    repository,
    credential,
    check_hours,
    auto_check,
    auto_install,
    checked_at,
    check_status,
    latest_version
});

async fn load(a: &App) -> Result<Stored> {
    Ok(db::query_as("SELECT provider,owner,repository,credential,check_hours,auto_check,auto_install,checked_at,check_status,latest_version FROM upgrade_settings WHERE id=1")
        .fetch_one(&a.db).await?)
}

// 比较稳定版的三段数字及 Debian 打包修订号，不按字符串字典序比较。
fn version(value: &str) -> Option<[u32; 4]> {
    fn integer(n: &str) -> Option<u32> {
        if n.is_empty()
            || n.len() > 1 && n.starts_with('0')
            || !n.bytes().all(|x| x.is_ascii_digit())
        {
            return None;
        }
        n.parse().ok()
    }
    let (app, revision) = value.split_once('-').unwrap_or((value, "0"));
    let mut parts = app.split('.');
    let result = [
        integer(parts.next()?)?,
        integer(parts.next()?)?,
        integer(parts.next()?)?,
        integer(revision)?,
    ];
    parts.next().is_none().then_some(result)
}

async fn status(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    admin(&a, &h).await?;
    let config = load(&a).await?;
    let installed = package::installed().await;
    let available = match &installed {
        Some(v) => package::available(v).await,
        None => false,
    };
    let newest = config.latest_version.filter(|latest| {
        version(latest) > version(installed.as_deref().unwrap_or(env!("CARGO_PKG_VERSION")))
    });
    Ok(Json(json!({
        "provider":config.provider,"owner":config.owner,"repository":config.repository,
        "token_configured":config.credential.is_some(),"gitea_base":a.gitea_base.as_ref().map(Url::as_str),
        "check_hours":config.check_hours,"auto_check":config.auto_check,"auto_install":config.auto_install,
        "checked_at":config.checked_at,"check_status":config.check_status,"latest_version":newest,
        "installed":installed.as_deref().unwrap_or(env!("CARGO_PKG_VERSION")),
        "install_available":available,"pending":available && package::pending(),"result":if installed.is_some() { package::result().await } else { None }
    })))
}

#[derive(Deserialize)]
struct Settings {
    provider: String,
    owner: String,
    repository: String,
    check_hours: i64,
    auto_check: bool,
    auto_install: bool,
    token: Option<String>,
    clear_token: bool,
}

fn busy() -> Error {
    Error(StatusCode::CONFLICT, "升级操作正在进行，请稍后再试")
}
fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b"-_.".contains(&x))
}

async fn save(State(a): State<App>, h: HeaderMap, Json(q): Json<Settings>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _guard = a.upgrade_lock.try_lock().map_err(|_| busy())?;
    if !matches!(q.provider.as_str(), "github" | "gitea") || !name(&q.owner) || !name(&q.repository)
    {
        return Err(bad("请选择平台，并填写有效的仓库所有者和仓库名"));
    }
    if q.provider == "gitea" && a.gitea_base.is_none() {
        return Err(bad("主机尚未配置可信 Gitea 地址"));
    }
    if !(1..=168).contains(&q.check_hours) || q.auto_install && !q.auto_check {
        return Err(bad("检查间隔须为 1 至 168 小时，自动安装需要开启定时检查"));
    }
    let old = load(&a).await?;
    let same = old.provider == q.provider && old.owner == q.owner && old.repository == q.repository;
    let changed = !same || q.clear_token || q.token.is_some();
    let credential = if let Some(token) = q.token {
        if q.clear_token
            || token.is_empty()
            || token.len() > 1024
            || !token.bytes().all(|byte| byte.is_ascii_graphic())
            || q.provider == "gitea" && token.contains(':')
        {
            return Err(bad("令牌格式无效"));
        }
        Some(crate::secrets::seal(
            &a.key,
            &token_context(&q.provider, &q.owner, &q.repository, a.gitea_base.as_ref()),
            token.as_bytes(),
        )?)
    } else if same && !q.clear_token {
        old.credential
    } else {
        None
    };
    db::query("UPDATE upgrade_settings SET provider=?,owner=?,repository=?,credential=?,check_hours=?,auto_check=?,auto_install=?,checked_at=?,check_status=?,latest_version=? WHERE id=1")
        .bind(q.provider).bind(q.owner).bind(q.repository).bind(credential).bind(q.check_hours)
        .bind(q.auto_check).bind(q.auto_install)
        .bind(if changed {None} else {old.checked_at})
        .bind(if changed {None} else {old.check_status})
        .bind(if changed {None} else {old.latest_version})
        .execute(&a.db).await?;
    Ok(done())
}

async fn record(a: &App, status: &str, latest: Option<&str>) -> Result<()> {
    db::query(
        "UPDATE upgrade_settings SET checked_at=?,check_status=?,latest_version=? WHERE id=1",
    )
    .bind(db::now())
    .bind(status)
    .bind(latest)
    .execute(&a.db)
    .await?;
    Ok(())
}

async fn look_up(
    a: &App,
    repository: &provider::Repository,
    installed: &str,
) -> Result<Option<provider::Candidate>> {
    let result = repository.newest(installed).await;
    match &result {
        Ok(Some(next)) => record(a, "available", Some(&next.version)).await?,
        Ok(None) => record(a, "current", None).await?,
        Err(_) => record(a, "failed", None).await?,
    }
    result
}

async fn check(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _guard = a.upgrade_lock.try_lock().map_err(|_| busy())?;
    let config = load(&a).await?;
    let installed = package::installed()
        .await
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
    look_up(&a, &provider::Repository::new(&a, &config)?, &installed).await?;
    Ok(done())
}

// 网页升级只对具备安装助手与可信签名配置的已安装实例开放。
async fn ready() -> Result<String> {
    if let Some(installed) = package::installed().await
        && package::available(&installed).await
    {
        if package::pending() {
            return Err(busy());
        }
        return Ok(installed);
    }
    Err(bad("此实例的 Debian 升级服务或可信签名密钥尚未配置"))
}

#[derive(Deserialize)]
struct Install {
    version: String,
}

// 安装时重新检查仓库，并与用户确认的版本核对，避免下载到刚发布的其他版本。
async fn install(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<Install>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _guard = a.upgrade_lock.try_lock().map_err(|_| busy())?;
    let installed = ready().await?;
    let config = load(&a).await?;
    let repository = provider::Repository::new(&a, &config)?;
    let candidate = look_up(&a, &repository, &installed)
        .await?
        .ok_or_else(|| bad("没有可安装的更高版本"))?;
    if q.version != candidate.version {
        return Err(bad("可用版本已变更，请重新检查并确认"));
    }
    let version = repository.stage(&installed, &candidate).await?;
    Ok(Json(json!({"queued":true,"version":version})))
}

async fn upload(State(a): State<App>, h: HeaderMap, body: Body) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _guard = a.upgrade_lock.try_lock().map_err(|_| busy())?;
    let installed = ready().await?;
    let signature = h
        .get("x-nexora-package-signature")
        .and_then(|h| h.to_str().ok())
        .filter(|s| s.len() <= 5500)
        .and_then(|s| STANDARD.decode(s).ok())
        .ok_or_else(|| bad("请选择有效的安装包签名文件"))?;
    let upload = package::Upload::new().await?;
    upload.local(&signature, body).await?;
    let version = upload.queue(&installed, None).await?;
    Ok(Json(json!({"queued":true,"version":version})))
}

/// 按保存的检查计划轮询发布，和手动检查、上传共用升级锁。
pub async fn worker(a: App) {
    let mut interval = tokio::time::interval(Duration::from_secs(60));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        if let Err(e) = automatic(&a).await {
            tracing::warn!(reason = e.1, "Automatic upgrade check could not finish");
        }
    }
}

async fn automatic(a: &App) -> Result<()> {
    let Ok(_guard) = a.upgrade_lock.try_lock() else {
        return Ok(());
    };
    let config = load(a).await?;
    if !config.auto_check
        || config
            .checked_at
            .is_some_and(|stamp| stamp > db::now() - config.check_hours * 3600)
        || package::pending()
    {
        return Ok(());
    }
    let installed = package::installed().await;
    let running = installed.as_deref().unwrap_or(env!("CARGO_PKG_VERSION"));
    let repository = match provider::Repository::new(a, &config) {
        Ok(repo) => repo,
        Err(err) => {
            record(a, "failed", None).await?;
            return Err(err);
        }
    };
    if let Some(candidate) = look_up(a, &repository, running).await?
        && config.auto_install
        && installed.is_some()
        && package::available(running).await
        && let Err(error) = repository.stage(running, &candidate).await
    {
        record(a, "install_failed", Some(&candidate.version)).await?;
        return Err(error);
    }
    Ok(())
}
