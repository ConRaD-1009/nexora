//! 注册 OIDC 协议路由并发布实例能力与签名公钥。

mod authorize;
mod tokens;

use crate::api::App;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use serde_json::{Value, json};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/oidc/jwks", get(jwks))
        .route("/oidc/authorize", get(authorize::authorize))
        .route("/oidc/token", post(tokens::token))
        .route(
            "/oidc/userinfo",
            get(tokens::userinfo).post(tokens::userinfo),
        )
}
pub fn interaction_routes() -> Router<App> {
    Router::new().route(
        "/interaction/{id}",
        get(authorize::interaction).post(authorize::decide),
    )
}
async fn discovery(State(a): State<App>) -> Json<Value> {
    Json(metadata(&a.origin))
}
/// 基于不可变的 Issuer 生成发现文档，不从请求 Host 推导协议地址。
pub(super) fn metadata(issuer: &str) -> Value {
    json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/oidc/authorize"),
        "token_endpoint": format!("{issuer}/oidc/token"),
        "userinfo_endpoint": format!("{issuer}/oidc/userinfo"),
        "jwks_uri": format!("{issuer}/oidc/jwks"),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code"],
        "subject_types_supported": ["pairwise"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "scopes_supported": ["openid","profile"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic","client_secret_post","none"],
        "claims_supported": ["iss","sub","aud","exp","iat","at_hash","nonce","preferred_username"],
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
        "request_parameter_supported": false,
        "request_uri_parameter_supported": false,
        "claims_parameter_supported": false
    })
}
// 发现端点只返回公开验签材料，不输出私钥或主体标识密钥。
async fn jwks(State(a): State<App>) -> Json<Value> {
    Json(a.authdock.jwks.clone())
}
