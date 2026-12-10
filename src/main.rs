use std::{env, error::Error, io, net::SocketAddr, path::PathBuf};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, get_service},
};
use serde::Serialize;
use sqlx::{
    SqlitePool,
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
    tokio::fs::create_dir_all(&data_dir).await?;
    let database = SqlitePoolOptions::new()
        .connect_with(
            SqliteConnectOptions::new()
                .filename(data_dir.join("nexora.sqlite3"))
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await?;
    MIGRATOR.run(&database).await?;

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/", get_service(ServeFile::new(index)))
        .nest_service("/assets", ServeDir::new(web_dir.join("assets")))
        .with_state(database.clone());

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

async fn health(State(database): State<SqlitePool>) -> (StatusCode, Json<Health>) {
    let ready = sqlx::query_scalar::<_, i64>("SELECT id FROM instance WHERE id = 1")
        .fetch_one(&database)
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
