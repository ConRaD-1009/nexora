use crate::db;
use crate::{account::admin, api::*};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/notifications", get(list))
        .route("/notifications/{name}", put(save))
        .route("/notifications/{name}/test", post(test))
        .route("/notifications/deliveries/{id}/retry", post(retry))
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Config {
    Bark {
        url: String,
        device_key: String,
    },
    Webhook {
        url: String,
        token: Option<String>,
    },
    Smtp {
        host: String,
        port: u16,
        username: String,
        password: String,
        from: String,
        to: String,
    },
}
#[derive(Deserialize)]
struct Settings {
    enabled: bool,
    file_saved: bool,
    auth_granted: Option<bool>,
    config: Option<Config>,
    clear: Option<bool>,
}
fn channel(name: &str) -> Result<&str> {
    match name {
        "bark" | "webhook" | "smtp" => Ok(name),
        _ => Err(missing()),
    }
}
fn https(value: &str) -> Result<url::Url> {
    let url = url::Url::parse(value).map_err(|_| bad("目标 URL 无效"))?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(bad("目标必须是 HTTPS 地址，且不含用户信息或片段"));
    }
    Ok(url)
}
impl Config {
    fn check(&self, name: &str) -> Result<()> {
        match (self, name) {
            (Self::Bark { url, device_key }, "bark") => {
                https(url)?;
                if device_key.is_empty()
                    || device_key.len() > 256
                    || device_key
                        .chars()
                        .any(|c| c.is_whitespace() || c.is_control())
                {
                    return Err(bad("Bark 设备密钥无效"));
                }
            }
            (Self::Webhook { url, .. }, "webhook") => {
                https(url)?;
            }
            (
                Self::Smtp {
                    host,
                    port,
                    from,
                    to,
                    ..
                },
                "smtp",
            ) => {
                if host.is_empty()
                    || !host
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
                    || *port == 0
                    || from.parse::<lettre::message::Mailbox>().is_err()
                    || to.parse::<lettre::message::Mailbox>().is_err()
                {
                    return Err(bad("SMTP 主机、端口或邮箱地址无效"));
                }
            }
            _ => return Err(bad("配置类型与通道不匹配")),
        }
        Ok(())
    }
}
async fn list(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    admin(&a, &h).await?;
    let channels: Vec<(String, bool, bool, bool)> = db::query_as(
        "SELECT name,enabled,file_saved,auth_granted FROM notification_channels ORDER BY name",
    )
    .fetch_all(&a.db)
    .await?;
    let deliveries: Vec<(i64, String, bool, String, i64, i64, String)> = db::query_as(
        "SELECT id,channel,test,status,attempts,next_at,event FROM deliveries ORDER BY id DESC LIMIT 40",
    )
    .fetch_all(&a.db)
    .await?;
    Ok(Json(
        json!({"channels":channels.into_iter().map(|(name,enabled,file_saved,auth_granted)|json!({"name":name,"enabled":enabled,"file_saved":file_saved,"auth_granted":auth_granted})).collect::<Vec<_>>(),"deliveries":deliveries.into_iter().map(|(id,channel,test,status,attempts,next_at,event)|json!({"id":id,"channel":channel,"test":test,"status":status,"attempts":attempts,"next_at":next_at,"event":if test{"test"}else{&event}})).collect::<Vec<_>>()}),
    ))
}
async fn save(
    State(a): State<App>,
    h: HeaderMap,
    Path(name): Path<String>,
    Json(q): Json<Settings>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    channel(&name)?;
    let mut tx = a.db.write().await?;
    let cleared = q.clear == Some(true);
    if cleared {
        if q.config.is_some() || q.enabled {
            return Err(bad("清除配置前请停用通道"));
        }
        db::query("DELETE FROM notification_channels WHERE name=?")
            .bind(&name)
            .execute(&mut tx)
            .await?;
    } else if let Some(config) = q.config {
        config.check(&name)?;
        let sealed = crate::secrets::seal(
            &a.key,
            &name,
            &serde_json::to_vec(&config).map_err(|_| internal())?,
        )?;
        let updated = db::query("UPDATE notification_channels SET enabled=?,file_saved=?,config=?,auth_granted=COALESCE(?,auth_granted) WHERE name=?")
            .bind(q.enabled).bind(q.file_saved).bind(&sealed).bind(q.auth_granted).bind(&name).execute(&mut tx).await?;
        if updated.rows_affected()==0 {
            db::query("INSERT INTO notification_channels(name,enabled,file_saved,config,auth_granted) VALUES (?,?,?,?,?)")
                .bind(&name).bind(q.enabled).bind(q.file_saved).bind(sealed).bind(q.auth_granted.unwrap_or_default()).execute(&mut tx).await?;
        }
    } else if db::query("UPDATE notification_channels SET enabled=?,file_saved=?,auth_granted=COALESCE(?,auth_granted) WHERE name=?")
        .bind(q.enabled)
        .bind(q.file_saved)
        .bind(q.auth_granted)
        .bind(&name)
        .execute(&mut tx)
        .await?
        .rows_affected()
        != 1
    {
        return Err(bad("请先输入通道配置"));
    }
    if cleared || !q.enabled {
        db::query("UPDATE deliveries SET status='cancelled' WHERE channel=? AND status='pending'")
            .bind(&name)
            .execute(&mut tx)
            .await?;
    }
    tx.commit().await?;
    Ok(done())
}
async fn test(State(a): State<App>, h: HeaderMap, Path(name): Path<String>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    channel(&name)?;
    if db::query("INSERT INTO deliveries(channel,operation,test,event,next_at) SELECT name,?,1,'test',? FROM notification_channels WHERE name=? AND enabled=1").bind(token()).bind(db::now()).bind(name).execute(&a.db).await?.rows_affected()!=1 {return Err(bad("请先配置并启用通道"));}
    Ok(done())
}
async fn retry(State(a): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    if db::query("UPDATE deliveries SET status='pending',attempts=0,next_at=? WHERE id=? AND status='failed' AND channel IN (SELECT name FROM notification_channels WHERE enabled=1)").bind(db::now()).bind(id).execute(&a.db).await?.rows_affected()!=1 {return Err(missing());}
    Ok(done())
}
pub enum Event {
    FileSaved,
    AuthGranted,
}

pub async fn enqueue(tx: &mut db::Transaction, event: Event, operation: &str) {
    let event = match event {
        Event::FileSaved => "file_saved",
        Event::AuthGranted => "auth_granted",
    };
    if db::query("INSERT INTO deliveries(channel,operation,event,next_at) SELECT c.name,?,?,? FROM notification_channels c WHERE c.enabled=1 AND CASE ? WHEN 'file_saved' THEN c.file_saved WHEN 'auth_granted' THEN c.auth_granted ELSE 0 END AND NOT EXISTS(SELECT 1 FROM deliveries d WHERE d.channel=c.name AND d.operation=?)")
        .bind(operation).bind(event).bind(db::now()).bind(event).bind(operation).execute(&mut *tx).await.is_err() {
        tracing::warn!(event, "Notification could not be queued");
    }
}

pub async fn worker(a: App, client: reqwest::Client) {
    let mut interval = tokio::time::interval(Duration::from_secs(2));
    loop {
        interval.tick().await;
        if tick(&a, &client).await.is_err() {
            tracing::warn!("Notification queue processing failed");
        }
    }
}
async fn tick(a: &App, client: &reqwest::Client) -> Result<()> {
    let candidate:Option<(i64,String,i64,String,bool,String)>=db::query_as("SELECT d.id,d.channel,d.attempts,c.config,d.test,d.event FROM deliveries d JOIN notification_channels c ON c.name=d.channel WHERE d.status='pending' AND d.next_at<=? AND c.enabled=1 ORDER BY d.next_at,d.id LIMIT 1").bind(db::now()).fetch_optional(&a.db).await?;
    let Some((id, name, attempts, config, test, event)) = candidate else {
        return Ok(());
    };
    let accepted = match crate::secrets::open(&a.key, &name, &config)
        .and_then(|bytes| serde_json::from_slice::<Config>(&bytes).map_err(|_| internal()))
    {
        Ok(config) => matches!(
            tokio::time::timeout(
                Duration::from_secs(15),
                send(client, config, if test { "test" } else { &event })
            )
            .await,
            Ok(Ok(()))
        ),
        Err(_) => false,
    };
    let attempt = attempts + 1;
    let status = if accepted {
        "accepted"
    } else if attempt >= 4 {
        "failed"
    } else {
        "pending"
    };
    db::query(
        "UPDATE deliveries SET status=?,attempts=?,next_at=? WHERE id=? AND status='pending'",
    )
    .bind(status)
    .bind(attempt)
    .bind(db::now() + (5_i64 << attempt))
    .bind(id)
    .execute(&a.db)
    .await?;
    Ok(())
}
async fn send(
    client: &reqwest::Client,
    config: Config,
    event: &str,
) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let title = match event {
        "test" => "Nexora 测试通知",
        "file_saved" => "FileDock 文件保存成功",
        "auth_granted" => "AuthDock 交互式授权成功",
        _ => return Err("Unsupported notification event".into()),
    };
    match config {
        Config::Bark { url, device_key } => {
            let reply = client
                .post(url)
                .json(&json!({"title":title,"body":title,"device_key":device_key}))
                .send()
                .await?
                .error_for_status()?;
            let mut reply = reply;
            let mut data = Vec::new();
            while let Some(chunk) = reply.chunk().await? {
                if data.len() + chunk.len() > 8192 {
                    return Err("Bark response too large".into());
                }
                data.extend_from_slice(&chunk);
            }
            if serde_json::from_slice::<Value>(&data)?["code"] != 200 {
                return Err("Bark rejected the notification".into());
            }
        }
        Config::Webhook { url, token } => {
            let req = client
                .post(url)
                .json(&json!({"event":event,"message":title}));
            let reply = if let Some(token) = token {
                req.bearer_auth(token)
            } else {
                req
            }
            .send()
            .await?;
            if !reply.status().is_success() {
                return Err("Webhook rejected the notification".into());
            }
        }
        Config::Smtp {
            host,
            port,
            username,
            password,
            from,
            to,
        } => {
            use lettre::{
                AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
                transport::smtp::authentication::Credentials,
            };
            let relay = if port == 465 {
                AsyncSmtpTransport::<Tokio1Executor>::relay(&host)?
            } else {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)?
            };
            let mut relay = relay.port(port).timeout(Some(Duration::from_secs(12)));
            if !username.is_empty() {
                relay = relay.credentials(Credentials::new(username, password));
            }
            relay
                .build()
                .send(
                    Message::builder()
                        .from(from.parse()?)
                        .to(to.parse()?)
                        .subject(title)
                        .body(title.to_owned())?,
                )
                .await?;
        }
    }
    Ok(())
}
