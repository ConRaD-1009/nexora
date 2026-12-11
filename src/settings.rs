use crate::{
    account::{admin, user},
    api::*,
    notifications::{Event, policy},
    tools::filedock,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<App> {
    Router::new().route("/apps/{app}", get(application).put(save_application))
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Application {
    Filedock,
    Authdock,
}
impl Application {
    fn event(self) -> Event {
        match self {
            Self::Filedock => Event::FileSaved,
            Self::Authdock => Event::AuthGranted,
        }
    }
}

async fn application(
    State(a): State<App>,
    h: HeaderMap,
    Path(app): Path<Application>,
) -> Result<Json<Value>> {
    let (_, _, role) = user(&a, &h).await?;
    let mut tx = a.db.read().await?;
    let notifications = policy::application(&mut tx, app.event(), role == "admin").await?;
    let storage = if matches!(app, Application::Filedock) {
        let value = filedock::storage(&mut tx).await?;
        let mut settings = json!({"quota_mib":value.quota_mib,"public_enabled":value.public_enabled,
            "limit_mib":filedock::LIMIT_MIB});
        if role == "admin" {
            settings["used"] = json!(value.used);
            settings["max_quota_mib"] = json!(filedock::MAX_QUOTA_MIB);
        }
        Some(settings)
    } else {
        None
    };
    tx.commit().await?;
    Ok(Json(
        json!({"notifications":notifications,"storage":storage}),
    ))
}

#[derive(Deserialize)]
struct AppSettings {
    app_allowed: bool,
    event_enabled: bool,
    channels: Vec<String>,
    storage: Option<StorageSettings>,
}
#[derive(Deserialize)]
struct StorageSettings {
    quota_mib: i64,
    public_enabled: bool,
}

async fn save_application(
    State(a): State<App>,
    h: HeaderMap,
    Path(app): Path<Application>,
    Json(q): Json<AppSettings>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let _file_lock = match (app, &q.storage) {
        (Application::Filedock, Some(_)) => Some(a.file_lock.lock().await),
        (Application::Authdock, Some(_)) => return Err(bad("AuthDock 不使用文件库配额")),
        (_, None) => None,
    };
    let mut tx = a.db.write().await?;
    if let Some(storage) = q.storage {
        filedock::update_storage(&mut tx, storage.quota_mib, storage.public_enabled).await?;
    }
    policy::update_application(
        &mut tx,
        app.event(),
        q.app_allowed,
        q.event_enabled,
        q.channels,
    )
    .await?;
    tx.commit().await?;
    Ok(done())
}
