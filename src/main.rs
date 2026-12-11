//! 启动 Nexora，装配数据库、业务路由与后台任务，并在退出时释放实例资源。

mod account;
mod api;
mod db;
mod notifications;
mod operations;
mod secrets;
mod settings;
mod tools;
mod upgrade;

use std::{env, error::Error, io, net::SocketAddr, path::PathBuf};

use aes_gcm::KeyInit;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::Redirect,
    routing::{get, get_service},
};
use serde::Serialize;
use tokio::{net::TcpListener, signal};
use tower_http::services::{ServeDir, ServeFile};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt::init();

    let listen: SocketAddr = env::var("NEXORA_LISTEN_ADDR")
        .or_else(|error| match error {
            env::VarError::NotPresent => Ok("127.0.0.1:3000".to_owned()),
            _ => Err(error),
        })?
        .parse()?;
    let data_dir = configured_path("NEXORA_DATA_DIR", "build/data");
    let web_dir = configured_path("NEXORA_WEB_DIR", "build/web/dist");
    let index = web_dir.join("index.html");
    if !tokio::fs::metadata(&index)
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        return Err(io::Error::other(format!(
            "workbench index is unavailable at {}; build the web console first",
            index.display()
        ))
        .into());
    }

    #[cfg(unix)]
    let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())?;

    let listener = TcpListener::bind(listen).await?;
    create_data_dir(&data_dir)?;
    // 先锁定数据目录，再打开数据库，防止多个实例同时操作对象文件和本地主密钥。
    let instance_lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir.join("instance.lock"))?;
    instance_lock.try_lock().map_err(io::Error::other)?;
    let (database, mysql_lease) = db::Pool::open(&data_dir).await?;

    // 既有实例默认复用已保存的 Issuer，避免部署参数省略时破坏 OIDC 与通行密钥绑定。
    let origin = match env::var("NEXORA_ORIGIN") {
        Ok(origin) => origin,
        Err(env::VarError::NotPresent) => tools::authdock::keys::Keys::stored_issuer(&database)
            .await?
            .unwrap_or(format!(
                "http://localhost:{}",
                listener.local_addr()?.port()
            )),
        Err(error) => return Err(error.into()),
    };
    let parsed = url::Url::parse(&origin)?;
    if parsed.origin().ascii_serialization() != origin
        || parsed.domain().is_none()
        || !(parsed.scheme() == "https"
            || parsed.scheme() == "http"
                && listen.ip().is_loopback()
                && parsed.domain() == Some("localhost"))
    {
        return Err(io::Error::other(
            "NEXORA_ORIGIN must be an HTTPS domain origin, or http://localhost with a loopback listener",
        )
        .into());
    }
    let objects = data_dir.join("objects");
    tokio::fs::create_dir_all(&objects).await?;
    // 实例已有加密数据时不能自动补建新主密钥，否则旧凭据将无法解密。
    if !data_dir.join("instance.key").try_exists()? && db::query_scalar::<bool>("SELECT EXISTS(SELECT 1 FROM notification_channels) OR EXISTS(SELECT 1 FROM users WHERE totp IS NOT NULL) OR EXISTS(SELECT 1 FROM authdock_signing) OR EXISTS(SELECT 1 FROM upgrade_settings WHERE credential IS NOT NULL OR gitea_base IS NOT NULL)").fetch_one(&database).await? {
        return Err(io::Error::other("Missing instance.key for encrypted data").into());
    }
    let key = load_key(&data_dir)?;
    let authdock = tools::authdock::keys::Keys::load(&database, &key, &origin).await?;
    let gitea_base = upgrade::configure_gitea(&database, &key).await?;
    let state = api::App {
        db: database.clone(),
        origin,
        listen_addr: listener.local_addr()?.to_string(),
        data_dir: std::path::absolute(&data_dir)?,
        web_dir: std::path::absolute(&web_dir)?,
        secure: parsed.scheme() == "https",
        objects,
        setup_file: data_dir.join("setup-code"),
        file_lock: Default::default(),
        upgrade_lock: Default::default(),
        gitea_base,
        pending_upload: Default::default(),
        key: key.into(),
        authdock: authdock.into(),
        passkeys: account::passkeys::Passkeys::new(&parsed)?.into(),
    };
    tools::filedock::clean(&state).await?;
    account::bootstrap(&state)
        .await
        .map_err(|_| io::Error::other("Unable to initialize account setup"))?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(12))
        .build()?;
    let worker = tokio::spawn(notifications::worker(state.clone(), client));
    let upgrade_worker = tokio::spawn(upgrade::worker(state.clone()));
    let file_lock = state.file_lock.clone();
    operations::log(
        &state,
        "info",
        "service",
        "Nexora 已启动",
        "数据库迁移与工作台准备完成。",
        None,
    )
    .await;
    // 动态接口单独装配审计与安全响应头，前端静态资源使用独立路由。
    let dynamic = Router::new()
        .nest("/api/account", account::routes())
        .nest(
            "/api/system",
            notifications::routes()
                .merge(operations::routes())
                .merge(settings::routes())
                .merge(upgrade::routes()),
        )
        .merge(tools::filedock::routes())
        .merge(tools::authdock::routes())
        .route(
            "/oidc/interaction/{id}",
            get_service(ServeFile::new(index.clone())),
        )
        .route("/api/health", get(health))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            operations::record_request,
        ))
        .layer(axum::middleware::map_response(
            |mut res: axum::response::Response| async move {
                use axum::http::{HeaderValue, header};
                res.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                res.headers_mut().insert(
                    header::REFERRER_POLICY,
                    HeaderValue::from_static("no-referrer"),
                );
                res.headers_mut().insert(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("frame-ancestors 'none'"),
                );
                res
            },
        ));
    let app = Router::new()
        .merge(dynamic)
        .route("/", get_service(ServeFile::new(index.clone())))
        .route("/account", get_service(ServeFile::new(index.clone())))
        .route(
            "/tools/filedock",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/tools/authdock",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/settings/notifications",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/settings/users",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/settings/runtime",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/settings/audit",
            get_service(ServeFile::new(index.clone())),
        )
        .route("/settings", get_service(ServeFile::new(index.clone())))
        .route(
            "/settings/apps/filedock",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/settings/apps/authdock",
            get_service(ServeFile::new(index.clone())),
        )
        .route(
            "/settings/upgrade",
            get_service(ServeFile::new(index.clone())),
        )
        .route("/logs", get_service(ServeFile::new(index.clone())))
        .route(
            "/settings/logs",
            get(|| async { Redirect::permanent("/logs") }),
        )
        .route(
            "/settings/backup",
            get_service(ServeFile::new(index.clone())),
        )
        .route("/share/files/{id}", get_service(ServeFile::new(index)))
        .nest_service("/assets", ServeDir::new(web_dir.join("assets")))
        .nest_service("/icons", ServeDir::new(web_dir.join("icons")))
        .with_state(state.clone());

    tracing::info!(address = %listener.local_addr()?, version = env!("CARGO_PKG_VERSION"), "Nexora started");
    let lease_watch = mysql_lease.clone();
    let lease_lost = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown_flag = lease_lost.clone();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let lease_failure = async move {
                match lease_watch {
                    Some(lease) => lease.lost().await,
                    None => std::future::pending().await,
                }
            };
            let terminate_signal = async {
                #[cfg(unix)]
                let _ = terminate.recv().await;
                #[cfg(not(unix))]
                std::future::pending::<()>().await;
            };
            tokio::select! {
                result = signal::ctrl_c() => {
                    if let Err(error) = result {
                        tracing::error!(%error, "Failed to listen for shutdown signal");
                    }
                },
                _ = terminate_signal => {},
                _ = lease_failure => {
                    shutdown_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                    tracing::error!("Lost the MySQL instance lock");
                },
            }
        })
        .await?;
    upgrade_worker.abort();
    let _ = upgrade_worker.await;
    worker.abort();
    let _ = worker.await;
    // 等待上传提交释放文件锁，再关闭数据库连接，避免中途截断文件落盘。
    let _pending_file_commit = file_lock.lock().await;
    if !lease_lost.load(std::sync::atomic::Ordering::Relaxed) {
        operations::log(
            &state,
            "info",
            "service",
            "Nexora 已停止",
            "监听已关闭，正在释放数据库。",
            None,
        )
        .await;
    }
    database.close().await;
    drop(mysql_lease);
    if lease_lost.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(io::Error::other("Lost the MySQL instance lock").into());
    }
    tracing::info!("Nexora stopped");
    Ok(())
}

fn configured_path(variable: &str, default: &str) -> PathBuf {
    env::var_os(variable).map_or_else(|| PathBuf::from(default), PathBuf::from)
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
}

// 以数据库读取确认就绪，进程能监听 HTTP 不代表数据服务可用。
async fn healthy(state: &api::App) -> bool {
    db::query_scalar::<i64>("SELECT id FROM instance WHERE id = 1")
        .fetch_one(&state.db)
        .await
        .is_ok()
}

async fn health(State(state): State<api::App>) -> (StatusCode, Json<Health>) {
    let ready = healthy(&state).await;
    let (code, status) = if ready {
        (StatusCode::OK, "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
    };
    (
        code,
        Json(Health {
            status,
            version: env!("CARGO_PKG_VERSION"),
        }),
    )
}

fn load_key(dir: &std::path::Path) -> io::Result<aes_gcm::Aes256Gcm> {
    use std::io::Write;
    let path = dir.join("instance.key");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            use rand::RngCore;
            let mut key = vec![0; 32];
            rand::rngs::OsRng.fill_bytes(&mut key);
            let mut options = std::fs::OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(path)?;
            file.write_all(&key)?;
            file.sync_all()?;
            key
        }
        Err(e) => return Err(e),
    };
    aes_gcm::Aes256Gcm::new_from_slice(&bytes).map_err(|_| io::Error::other("Invalid instance key"))
}

fn create_data_dir(path: &std::path::Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}
