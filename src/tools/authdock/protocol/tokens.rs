//! 处理授权码兑换与 UserInfo 请求，校验客户端、登录会话和授权范围。

use crate::db;
use crate::{
    account,
    api::{self, App},
};
use axum::{
    Form, Json,
    extract::{State, rejection::FormRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(super) struct OAuthError {
    code: &'static str,
    status: StatusCode,
    authenticate: Option<&'static str>,
}
type OAuthResult<T> = std::result::Result<T, OAuthError>;
impl IntoResponse for OAuthError {
    fn into_response(self) -> Response {
        let mut response = (self.status, Json(json!({"error":self.code}))).into_response();
        if let Some(challenge) = self.authenticate {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static(challenge),
            );
        }
        response
    }
}
impl From<sqlx::Error> for OAuthError {
    fn from(_: sqlx::Error) -> Self {
        tracing::warn!("AuthDock database operation failed");
        api::internal().into()
    }
}
impl From<api::Error> for OAuthError {
    fn from(_: api::Error) -> Self {
        Self {
            code: "server_error",
            status: StatusCode::INTERNAL_SERVER_ERROR,
            authenticate: None,
        }
    }
}
fn invalid(code: &'static str) -> OAuthError {
    OAuthError {
        code,
        status: StatusCode::BAD_REQUEST,
        authenticate: None,
    }
}
fn invalid_client() -> OAuthError {
    OAuthError {
        code: "invalid_client",
        status: StatusCode::UNAUTHORIZED,
        authenticate: Some("Basic realm=\"AuthDock\""),
    }
}
fn invalid_token() -> OAuthError {
    OAuthError {
        code: "invalid_token",
        status: StatusCode::UNAUTHORIZED,
        authenticate: Some("Bearer error=\"invalid_token\""),
    }
}

#[derive(Deserialize)]
pub(super) struct TokenForm {
    grant_type: String,
    client_id: Option<String>,
    client_secret: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
}
#[derive(sqlx::FromRow)]
struct Code {
    client_id: String,
    user_id: i64,
    session_digest: String,
    redirect_uri: String,
    challenge: String,
    nonce: Option<String>,
    profile: bool,
}
db::mysql_rows::mysql_record!(Code {
    client_id,
    user_id,
    session_digest,
    redirect_uri,
    challenge,
    nonce,
    profile
});

#[derive(Serialize)]
struct IdToken<'a> {
    iss: &'a str,
    sub: &'a str,
    aud: &'a str,
    iat: i64,
    exp: i64,
    at_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<&'a str>,
}
const ACCESS_TTL: i64 = 600;

fn is_token(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn valid_verifier(s: &str) -> bool {
    (43..=128).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
}
// 区分 Basic 与表单凭据的来源，避免同一请求混用两套客户端认证信息。
fn credentials(h: &HeaderMap, q: &TokenForm) -> OAuthResult<(String, Option<String>)> {
    let (id, secret) = if let Some(auth) = h.get(header::AUTHORIZATION) {
        let (scheme, text) = auth
            .to_str()
            .ok()
            .and_then(|text| text.split_once(' '))
            .ok_or_else(invalid_client)?;
        if h.get_all(header::AUTHORIZATION).iter().count() != 1
            || !scheme.eq_ignore_ascii_case("Basic")
            || q.client_secret.is_some()
            || text.len() > 256
        {
            return Err(invalid_client());
        }
        let pair = STANDARD
            .decode(text.trim())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(invalid_client)?;
        let (id, secret) = pair.split_once(':').ok_or_else(invalid_client)?;
        if q.client_id
            .as_deref()
            .is_some_and(|provided| provided != id)
        {
            return Err(invalid_client());
        }
        (id.to_owned(), Some(secret.to_owned()))
    } else {
        (
            q.client_id.clone().ok_or_else(invalid_client)?,
            q.client_secret.clone(),
        )
    };
    if !is_token(&id) || secret.as_ref().is_some_and(|s| !is_token(s)) {
        return Err(invalid_client());
    }
    Ok((id, secret))
}

/// 兑换一次性授权码。校验客户端、回调地址、PKCE 和会话后再签发令牌。
pub(super) async fn token(
    State(a): State<App>,
    h: HeaderMap,
    form: std::result::Result<Form<TokenForm>, FormRejection>,
) -> OAuthResult<Json<Value>> {
    let Form(q) = form.map_err(|_| invalid("invalid_request"))?;
    if q.grant_type != "authorization_code" {
        return Err(invalid("unsupported_grant_type"));
    }
    let (client, secret) = credentials(&h, &q)?;
    let raw_code = q
        .code
        .as_deref()
        .filter(|s| is_token(s))
        .ok_or_else(|| invalid("invalid_grant"))?;
    let verifier = q
        .code_verifier
        .as_deref()
        .filter(|s| valid_verifier(s))
        .ok_or_else(|| invalid("invalid_request"))?;
    let redirect = q
        .redirect_uri
        .as_deref()
        .ok_or_else(|| invalid("invalid_request"))?;
    let mut tx = a.db.write().await?;
    let (sector, stored): (String, Option<String>) =
        db::query_as("SELECT sector,secret_digest FROM authdock_clients WHERE id=? AND enabled=1")
            .bind(&client)
            .fetch_optional(&mut tx)
            .await?
            .ok_or_else(invalid_client)?;
    match (stored, secret) {
        (None, None) => {}
        (Some(stored), Some(secret))
            if stored.len() == 64
                && openssl::memcmp::eq(stored.as_bytes(), api::digest(&secret).as_bytes()) => {}
        _ => return Err(invalid_client()),
    }
    let code_digest = api::digest(raw_code);
    let row:Code=db::query_as("SELECT client_id,user_id,session_digest,redirect_uri,challenge,nonce,profile FROM authdock_codes WHERE digest=? AND expires>?")
        .bind(&code_digest).bind(db::now()).fetch_optional(&mut tx).await?.ok_or_else(||invalid("invalid_grant"))?;
    if row.client_id != client
        || row.redirect_uri != redirect
        || row.challenge != URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
    {
        return Err(invalid("invalid_grant"));
    }
    if account::session(&mut tx, &row.session_digest)
        .await?
        .is_none_or(|u| u.0 != row.user_id)
    {
        return Err(invalid("invalid_grant"));
    }
    let now = db::now();
    let access = api::token();
    let sub = a.authdock.subject(&sector, row.user_id)?;
    let jwt = a.authdock.sign(&IdToken {
        iss: &a.origin,
        sub: &sub,
        aud: &client,
        iat: now,
        exp: now + 300,
        at_hash: URL_SAFE_NO_PAD.encode(&Sha256::digest(access.as_bytes())[..16]),
        nonce: row.nonce.as_deref(),
    })?;
    // 消费授权码与保存访问令牌在同一事务内完成，防止重复使用。
    db::query("DELETE FROM authdock_codes WHERE digest=?")
        .bind(code_digest)
        .execute(&mut tx)
        .await?;
    db::query("INSERT INTO authdock_access VALUES(?,?,?,?,?,?)")
        .bind(api::digest(&access))
        .bind(client)
        .bind(row.user_id)
        .bind(row.session_digest)
        .bind(row.profile)
        .bind(now + ACCESS_TTL)
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "id_token":jwt,"access_token":access,"token_type":"Bearer","expires_in":ACCESS_TTL,
        "scope":if row.profile{"openid profile"}else{"openid"}
    })))
}

/// 根据令牌的授权范围返回身份信息，已失效的客户端或会话不能继续查询。
pub(super) async fn userinfo(State(a): State<App>, h: HeaderMap) -> OAuthResult<Json<Value>> {
    if h.get_all(header::AUTHORIZATION).iter().count() != 1 {
        return Err(invalid_token());
    }
    let raw = h
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, token)| scheme.eq_ignore_ascii_case("Bearer") && is_token(token))
        .map(|(_, token)| token)
        .ok_or_else(invalid_token)?;
    let mut tx = a.db.read().await?;
    let (sector,user,sid,profile):(String,i64,String,bool)=db::query_as("SELECT c.sector,t.user_id,t.session_digest,t.profile FROM authdock_access t JOIN authdock_clients c ON t.client_id=c.id WHERE t.digest=? AND c.enabled=1 AND t.expires>?")
        .bind(api::digest(raw)).bind(db::now()).fetch_optional(&mut tx).await?.ok_or_else(invalid_token)?;
    let (_, name, _) = account::session(&mut tx, &sid)
        .await?
        .filter(|u| u.0 == user)
        .ok_or_else(invalid_token)?;
    let sub = a.authdock.subject(&sector, user)?;
    tx.commit().await?;
    Ok(Json(if profile {
        json!({"sub":sub,"preferred_username":name})
    } else {
        json!({"sub":sub})
    }))
}
