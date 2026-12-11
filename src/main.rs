mod account;
mod api;
mod notifications;
mod secrets;
mod tools;

use std::{env, error::Error, io, net::SocketAddr, path::PathBuf};

use aes_gcm::KeyInit;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, get_service},
};
use serde::Serialize;
use sqlx::{
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tokio::{net::TcpListener, signal};
use tower_http::services::{ServeDir, ServeFile};

static MIGRATOR: Migrator = sqlx::migrate!();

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
    let instance_lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir.join("instance.lock"))?;
    instance_lock.try_lock().map_err(io::Error::other)?;
    let database = SqlitePoolOptions::new()
        .connect_with(
            SqliteConnectOptions::new()
                .filename(data_dir.join("nexora.sqlite3"))
                .create_if_missing(true)
                .busy_timeout(std::time::Duration::from_secs(5))
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await?;
    MIGRATOR.run(&database).await?;

    let origin = env::var("NEXORA_ORIGIN").unwrap_or_else(|_| {
        url::Url::parse(&format!("http://localhost:{}", listen.port()))
            .map_or_else(|_| String::new(), |u| u.origin().ascii_serialization())
    });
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
    if !data_dir.join("instance.key").try_exists()? && sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM notification_channels) OR EXISTS(SELECT 1 FROM users WHERE totp IS NOT NULL) OR EXISTS(SELECT 1 FROM authdock_signing)").fetch_one(&database).await? {
        return Err(io::Error::other("Missing instance.key for encrypted data").into());
    }
    let key = load_key(&data_dir)?;
    let authdock = tools::authdock::keys::Keys::load(&database, &key, &origin).await?;
    let state = api::App {
        db: database.clone(),
        origin,
        secure: parsed.scheme() == "https",
        objects,
        setup_file: data_dir.join("setup-code"),
        file_lock: Default::default(),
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
    let file_lock = state.file_lock.clone();
    let dynamic = Router::new()
        .nest("/api/account", account::routes())
        .nest("/api/system", notifications::routes())
        .merge(tools::filedock::routes())
        .merge(tools::authdock::routes())
        .route(
            "/oidc/interaction/{id}",
            get_service(ServeFile::new(index.clone())),
        )
        .route("/api/health", get(health))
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
        .route("/", get_service(ServeFile::new(index)))
        .nest_service("/assets", ServeDir::new(web_dir.join("assets")))
        .nest_service("/icons", ServeDir::new(web_dir.join("icons")))
        .with_state(state);

    tracing::info!(address = %listener.local_addr()?, version = env!("CARGO_PKG_VERSION"), "Nexora started");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            #[cfg(unix)]
            let result = tokio::select! {
                result = signal::ctrl_c() => result,
                _ = terminate.recv() => Ok(()),
            };
            #[cfg(not(unix))]
            let result = signal::ctrl_c().await;

            if let Err(error) = result {
                tracing::error!(%error, "Failed to listen for shutdown signal");
            }
        })
        .await?;
    worker.abort();
    let _ = worker.await;
    let _pending_file_commit = file_lock.lock().await;
    database.close().await;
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

async fn health(State(state): State<api::App>) -> (StatusCode, Json<Health>) {
    let ready = sqlx::query_scalar::<_, i64>("SELECT id FROM instance WHERE id = 1")
        .fetch_one(&state.db)
        .await
        .is_ok();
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
