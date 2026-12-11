use super::super::parse_redirect;
use crate::{
    account,
    api::*,
    notifications::{self, Event},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Redirect,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Sqlite, Transaction};
use url::Url;

#[derive(Deserialize)]
pub(super) struct Authorize {
    client_id: String,
    redirect_uri: String,
    response_type: Option<String>,
    scope: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    state: Option<String>,
    nonce: Option<String>,
    response_mode: Option<String>,
    prompt: Option<String>,
    max_age: Option<String>,
    request: Option<String>,
    request_uri: Option<String>,
    claims: Option<String>,
}
#[derive(sqlx::FromRow)]
struct Pending {
    client_id: String,
    redirect_uri: String,
    challenge: String,
    nonce: Option<String>,
    state: Option<String>,
    profile: bool,
    name: String,
}

pub(super) async fn authorize(
    State(a): State<App>,
    h: HeaderMap,
    Query(q): Query<Authorize>,
) -> Result<Redirect> {
    let target = parse_redirect(&q.redirect_uri)?;
    if !sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM authdock_redirects r JOIN authdock_clients c ON c.id=r.client_id WHERE c.enabled=1 AND r.client_id=? AND r.uri=?)")
        .bind(&q.client_id).bind(&q.redirect_uri).fetch_one(&a.db).await? {
        return Err(bad("未注册的客户端、应用已停用或回调地址不匹配"));
    }
    if q.state
        .as_ref()
        .is_some_and(|s| s.len() > 1024 || s.chars().any(char::is_control))
    {
        return Err(bad("state 无效"));
    }
    let reject = |error: &str| callback(&a, target.clone(), "error", error, q.state.as_deref());
    if q.response_type.as_deref() != Some("code") {
        return Ok(reject("unsupported_response_type"));
    }
    if q.response_mode
        .as_deref()
        .is_some_and(|mode| mode != "query")
    {
        return Ok(reject("invalid_request"));
    }
    if q.request.is_some() {
        return Ok(reject("request_not_supported"));
    }
    if q.request_uri.is_some() {
        return Ok(reject("request_uri_not_supported"));
    }
    let scope: Vec<_> = q
        .scope
        .as_deref()
        .unwrap_or_default()
        .split_ascii_whitespace()
        .collect();
    if !scope.contains(&"openid") || scope.iter().any(|s| !matches!(*s, "openid" | "profile")) {
        return Ok(reject("invalid_scope"));
    }
    if q.max_age.is_some()
        || q.claims.is_some()
        || q.prompt
            .as_deref()
            .is_some_and(|p| !matches!(p, "none" | "consent"))
        || q.nonce
            .as_ref()
            .is_some_and(|n| n.is_empty() || n.len() > 1024 || n.chars().any(char::is_control))
    {
        return Ok(reject("invalid_request"));
    }
    let Some(challenge) = q
        .code_challenge
        .as_deref()
        .filter(|c| c.len() == 43 && URL_SAFE_NO_PAD.decode(c).is_ok_and(|v| v.len() == 32))
        .filter(|_| q.code_challenge_method.as_deref() == Some("S256"))
    else {
        return Ok(reject("invalid_request"));
    };
    let profile = scope.contains(&"profile");
    if q.prompt.as_deref() == Some("none") {
        let Some(sid) = account::session_digest(&h) else {
            return Ok(reject("login_required"));
        };
        let mut tx = a.db.begin_with("BEGIN IMMEDIATE").await?;
        let Some((user, _, _)) = account::session(&mut *tx, &sid).await? else {
            return Ok(reject("login_required"));
        };
        if !sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM authdock_grants g JOIN authdock_clients c ON c.id=g.client_id WHERE g.client_id=? AND g.user_id=? AND (g.profile OR NOT ?) AND c.enabled=1)")
            .bind(&q.client_id).bind(user).bind(profile).fetch_one(&mut *tx).await? {
            return Ok(reject("consent_required"));
        }
        let pending = Pending {
            client_id: q.client_id,
            redirect_uri: q.redirect_uri,
            challenge: challenge.into(),
            nonce: q.nonce,
            state: q.state,
            profile,
            name: String::new(),
        };
        purge_expired(&mut tx).await?;
        let code = issue(&mut tx, &pending, user, &sid).await?;
        tx.commit().await?;
        return Ok(callback(
            &a,
            target,
            "code",
            &code,
            pending.state.as_deref(),
        ));
    }
    let id = crate::api::token();
    let mut tx = a.db.begin_with("BEGIN IMMEDIATE").await?;
    purge_expired(&mut tx).await?;
    if sqlx::query("INSERT INTO authdock_requests SELECT ?,c.id,?,?,?,?,?,unixepoch()+600 FROM authdock_clients c WHERE c.id=? AND c.enabled=1 AND (SELECT count(*) FROM authdock_requests r WHERE r.client_id=c.id)<128")
        .bind(digest(&id)).bind(&q.redirect_uri).bind(challenge).bind(&q.nonce).bind(&q.state).bind(profile).bind(&q.client_id).execute(&mut *tx).await?.rows_affected()==0 {
        return Ok(reject("temporarily_unavailable"));
    }
    tx.commit().await?;
    Ok(Redirect::to(&format!("/oidc/interaction/{id}")))
}

async fn purge_expired(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
    sqlx::query("DELETE FROM authdock_requests WHERE expires<=unixepoch()")
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM authdock_codes WHERE expires<=unixepoch()")
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM authdock_access WHERE expires<=unixepoch()")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn callback(a: &App, mut target: Url, k: &str, v: &str, state: Option<&str>) -> Redirect {
    let mut params = target.query_pairs_mut();
    params.append_pair(k, v).append_pair("iss", &a.origin);
    if let Some(state) = state {
        params.append_pair("state", state);
    }
    drop(params);
    Redirect::to(target.as_str())
}

async fn pending<'e>(db: impl sqlx::Executor<'e, Database = Sqlite>, id: &str) -> Result<Pending> {
    sqlx::query_as("SELECT r.client_id,r.redirect_uri,r.challenge,r.nonce,r.state,r.profile,c.name FROM authdock_requests r JOIN authdock_clients c ON c.id=r.client_id WHERE r.id=? AND r.expires>unixepoch() AND c.enabled=1")
        .bind(digest(id)).fetch_optional(db).await?.ok_or_else(missing)
}
pub(super) async fn interaction(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    let request = pending(&a.db, &id).await?;
    let user = if let Some(sid) = account::session_digest(&h) {
        account::session(&a.db, &sid).await?
    } else {
        None
    };
    let origin = parse_redirect(&request.redirect_uri)?
        .origin()
        .ascii_serialization();
    Ok(Json(json!({
        "application":request.name,"destination":origin,"profile":request.profile,
        "user":user.map(|(id,name,_)|json!({"id":id,"name":name}))
    })))
}
#[derive(Deserialize)]
pub(super) struct Decision {
    allow: bool,
    user_id: Option<i64>,
}
pub(super) async fn decide(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(q): Json<Decision>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let mut tx = a.db.begin_with("BEGIN IMMEDIATE").await?;
    let request = pending(&mut *tx, &id).await?;
    let target = parse_redirect(&request.redirect_uri)?;
    let redirect = if q.allow {
        let sid = account::session_digest(&h).ok_or_else(denied)?;
        let (user, _, _) = account::session(&mut *tx, &sid).await?.ok_or_else(denied)?;
        if Some(user) != q.user_id {
            return Err(bad("登录账户已变更，请刷新后确认"));
        }
        sqlx::query("INSERT INTO authdock_grants VALUES(?,?,?) ON CONFLICT(client_id,user_id) DO UPDATE SET profile=MAX(profile,excluded.profile)")
            .bind(&request.client_id).bind(user).bind(request.profile).execute(&mut *tx).await?;
        let code = issue(&mut tx, &request, user, &sid).await?;
        notifications::enqueue(&mut tx, Event::AuthGranted, &digest(&id)).await;
        callback(&a, target, "code", &code, request.state.as_deref())
    } else {
        callback(
            &a,
            target,
            "error",
            "access_denied",
            request.state.as_deref(),
        )
    };
    sqlx::query("DELETE FROM authdock_requests WHERE id=?")
        .bind(digest(&id))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    use axum::response::IntoResponse;
    let response = redirect.into_response();
    let location = response
        .headers()
        .get(axum::http::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(internal)?;
    Ok(Json(json!({"redirect":location})))
}
async fn issue(
    tx: &mut Transaction<'_, Sqlite>,
    r: &Pending,
    user: i64,
    sid: &str,
) -> Result<String> {
    let code = crate::api::token();
    sqlx::query("INSERT INTO authdock_codes VALUES(?,?,?,?,?,?,?,?,unixepoch()+120)")
        .bind(digest(&code))
        .bind(&r.client_id)
        .bind(user)
        .bind(sid)
        .bind(&r.redirect_uri)
        .bind(&r.challenge)
        .bind(&r.nonce)
        .bind(r.profile)
        .execute(&mut **tx)
        .await?;
    Ok(code)
}
