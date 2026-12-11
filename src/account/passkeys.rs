//! 实现基于 WebAuthn 的通行密钥注册、登录和凭据管理。

use crate::api::*;
use crate::db;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use webauthn_rs::prelude::*;

enum Ceremony {
    Register(i64, String, PasskeyRegistration),
    Login(i64, PasskeyAuthentication),
}
/// 按实例 Origin 配置的 WebAuthn 校验器，由注册和登录流程共用。
pub struct Passkeys {
    service: Webauthn,
    pending: std::sync::Mutex<HashMap<String, (Instant, Ceremony)>>,
}
impl Passkeys {
    /// 由实例 Origin 提取依赖方域名，校验只能针对该站点完成的通行密钥操作。
    pub fn new(origin: &url::Url) -> std::io::Result<Self> {
        let host = origin
            .host_str()
            .ok_or_else(|| std::io::Error::other("Invalid WebAuthn origin"))?;
        let service = WebauthnBuilder::new(host, origin)
            .and_then(|builder| builder.rp_name("Nexora").build())
            .map_err(std::io::Error::other)?;
        Ok(Self {
            service,
            pending: Default::default(),
        })
    }
    fn add(&self, ceremony: Ceremony) -> Result<String> {
        let mut map = self.pending.lock().map_err(|_| internal())?;
        map.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(180));
        if map.len() >= 128 {
            return Err(Error(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "请稍后重试",
            ));
        }
        let id = token();
        map.insert(id.clone(), (Instant::now(), ceremony));
        Ok(id)
    }
    fn take(&self, id: &str) -> Result<Ceremony> {
        let (time, ceremony) = self
            .pending
            .lock()
            .map_err(|_| internal())?
            .remove(id)
            .ok_or_else(denied)?;
        if time.elapsed() >= Duration::from_secs(180) {
            return Err(denied());
        }
        Ok(ceremony)
    }
}
pub fn routes() -> Router<App> {
    Router::new()
        .route("/passkeys", get(list))
        .route("/passkeys/{id}", axum::routing::delete(remove))
        .route(
            "/passkeys/register",
            post(register_start).put(register_finish),
        )
        .route("/passkeys/login", post(login_start).put(login_finish))
}
async fn records(a: &App, id: i64) -> Result<Vec<Passkey>> {
    let rows: Vec<String> = db::query_scalar("SELECT data FROM passkeys WHERE user_id=?")
        .bind(id)
        .fetch_all(&a.db)
        .await?;
    rows.iter()
        .map(|json| serde_json::from_str(json).map_err(|_| internal()))
        .collect()
}
async fn list(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    let (id, _, _) = super::user(&a, &h).await?;
    let rows: Vec<String> = db::query_scalar("SELECT credential FROM passkeys WHERE user_id=?")
        .bind(id)
        .fetch_all(&a.db)
        .await?;
    Ok(Json(json!({"credentials":rows})))
}
async fn remove(
    State(a): State<App>,
    h: HeaderMap,
    Path(credential): Path<String>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (id, _, _) = super::user(&a, &h).await?;
    if db::query("DELETE FROM passkeys WHERE user_id=? AND credential=?")
        .bind(id)
        .bind(credential)
        .execute(&a.db)
        .await?
        .rows_affected()
        != 1
    {
        return Err(missing());
    }
    Ok(done())
}
// 注册挑战关联当前登录账户，浏览器回传凭据后仍需检查挑战所属账户。
async fn register_start(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (id, name, _) = super::user(&a, &h).await?;
    let keys = records(&a, id).await?;
    if keys.len() >= 10 {
        return Err(bad("最多注册十个通行密钥"));
    }
    let excluded = Some(keys.iter().map(|key| key.cred_id().clone()).collect());
    let handle = uuid::Uuid::from_u128(id as u128);
    let (options, state) = a
        .passkeys
        .service
        .start_passkey_registration(handle, &name, &name, excluded)
        .map_err(|_| internal())?;
    let id = a.passkeys.add(Ceremony::Register(
        id,
        digest(super::cookie(&h).ok_or_else(denied)?),
        state,
    ))?;
    Ok(Json(json!({"id":id,"options":options})))
}
#[derive(Deserialize)]
struct Complete<T> {
    id: String,
    credential: T,
}
async fn register_finish(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<Complete<RegisterPublicKeyCredential>>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (id, _, _) = super::user(&a, &h).await?;
    let Ceremony::Register(owner, session, state) = a.passkeys.take(&q.id)? else {
        return Err(denied());
    };
    if id != owner || digest(super::cookie(&h).ok_or_else(denied)?) != session {
        return Err(denied());
    }
    let key = a
        .passkeys
        .service
        .finish_passkey_registration(&q.credential, &state)
        .map_err(|_| bad("通行密钥注册验证未通过"))?;
    let key_id = hex::encode(key.cred_id());
    if db::query("INSERT INTO passkeys SELECT ?,u.id,? FROM users u JOIN sessions s ON s.user_id=u.id WHERE u.id=? AND u.active=1 AND s.digest=? AND s.expires>? AND (SELECT count(*) FROM passkeys WHERE user_id=u.id)<10").bind(key_id).bind(serde_json::to_string(&key).map_err(|_|internal())?).bind(id).bind(session).bind(db::now()).execute(&a.db).await?.rows_affected()!=1{return Err(denied());}
    Ok(done())
}
#[derive(Deserialize)]
struct Start {
    name: String,
}
async fn login_start(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<Start>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let id: i64 = db::query_scalar("SELECT id FROM users WHERE name=? AND active=1")
        .bind(super::name(&q.name)?)
        .fetch_optional(&a.db)
        .await?
        .ok_or_else(denied)?;
    let keys = records(&a, id).await?;
    let (options, state) = a
        .passkeys
        .service
        .start_passkey_authentication(&keys)
        .map_err(|_| denied())?;
    let id = a.passkeys.add(Ceremony::Login(id, state))?;
    Ok(Json(json!({"id":id,"options":options})))
}
// 完成挑战后重新确认账户状态，并持久化本次验证产生的凭据信息。
async fn login_finish(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<Complete<PublicKeyCredential>>,
) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    let Ceremony::Login(id, state) = a.passkeys.take(&q.id)? else {
        return Err(denied());
    };
    let auth = a
        .passkeys
        .service
        .finish_passkey_authentication(&q.credential, &state)
        .map_err(|_| denied())?;
    let credential = hex::encode(auth.cred_id());
    let mut tx = a.db.write().await?;
    let stored:String=db::query_scalar("SELECT p.data FROM passkeys p JOIN users u ON u.id=p.user_id WHERE p.credential=? AND p.user_id=? AND u.active=1").bind(&credential).bind(id).fetch_optional(&mut tx).await?.ok_or_else(denied)?;
    let mut key: Passkey = serde_json::from_str(&stored).map_err(|_| internal())?;
    key.update_credential(&auth).ok_or_else(denied)?;
    db::query("UPDATE passkeys SET data=? WHERE credential=?")
        .bind(serde_json::to_string(&key).map_err(|_| internal())?)
        .bind(credential)
        .execute(&mut tx)
        .await?;
    let raw = token();
    db::query("INSERT INTO sessions VALUES (?,?,?)")
        .bind(digest(&raw))
        .bind(id)
        .bind(db::now() + super::TTL)
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    Ok((super::set_cookie(&a, &raw, super::TTL)?, done()))
}
