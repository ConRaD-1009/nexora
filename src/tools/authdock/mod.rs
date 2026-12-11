pub(crate) mod keys;
mod management;
mod protocol;

use crate::api::{App, Result, bad};
use axum::Router;
use url::{Host, Url};

pub fn routes() -> Router<App> {
    protocol::routes().nest(
        "/api/authdock",
        management::routes().merge(protocol::interaction_routes()),
    )
}

pub fn personal_routes() -> Router<App> {
    management::personal_routes()
}

fn parse_redirect(raw: &str) -> Result<Url> {
    if raw.len() > 2048
        || !raw.is_ascii()
        || raw
            .bytes()
            .any(|b| b.is_ascii_control() || b == b' ' || b == b'\\')
    {
        return Err(bad("回调地址须为有效的 ASCII URL"));
    }
    let url = Url::parse(raw).map_err(|_| bad("回调地址无效"))?;
    let loopback = match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    if !(url.scheme() == "https" && raw.starts_with("https://")
        || url.scheme() == "http" && loopback && raw.starts_with("http://"))
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(bad(
            "回调地址必须为 HTTPS 或本机回环 HTTP，并且不能含登录信息或片段",
        ));
    }
    if url.query_pairs().any(|(k, _)| {
        matches!(
            k.as_ref(),
            "code" | "state" | "error" | "error_description" | "error_uri" | "iss"
        )
    }) {
        return Err(bad("回调地址不能包含保留的 OIDC 查询参数"));
    }
    Ok(url)
}
