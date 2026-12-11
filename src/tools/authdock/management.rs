//! 管理 OIDC 客户端与授权，隔离管理员操作和账户自身的授权操作。

use super::{parse_redirect, protocol::metadata};
use crate::db;
use crate::{account, api::*};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/clients", get(clients).post(create))
        .route(
            "/clients/{id}",
            get(detail).post(change_status).patch(update_redirects),
        )
        .route("/clients/{id}/rotate", post(rotate))
        .route("/clients/{id}/grants", get(grants))
        .route("/clients/{id}/grants/{user}", delete(revoke))
        .route("/grants", get(my_grants))
        .route("/grants/{id}", delete(revoke_own_admin))
}
#[derive(sqlx::FromRow, Serialize)]
struct Client {
    id: String,
    name: String,
    confidential: bool,
    enabled: bool,
}
db::mysql_rows::mysql_record!(Client {
    id,
    name,
    confidential,
    enabled
});

async fn clients(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    account::admin(&a, &h).await?;
    let rows:Vec<Client>=db::query_as("SELECT id,name,secret_digest IS NOT NULL AS confidential,enabled FROM authdock_clients ORDER BY name,id").fetch_all(&a.db).await?;
    let redirects: Vec<(String, String)> =
        db::query_as("SELECT client_id,uri FROM authdock_redirects ORDER BY uri")
            .fetch_all(&a.db)
            .await?;
    Ok(Json(
        json!({"metadata":metadata(&a.origin),"clients":rows.into_iter().map(|c| {
        let uris:Vec<_>=redirects.iter().filter(|(id,_)|id==&c.id).map(|(_,uri)|uri).collect();
        json!({"id":c.id,"name":c.name,"confidential":c.confidential,"enabled":c.enabled,"redirect_uris":uris})
    }).collect::<Vec<_>>()}),
    ))
}
async fn detail(State(a): State<App>, h: HeaderMap, Path(id): Path<String>) -> Result<Json<Value>> {
    account::admin(&a, &h).await?;
    let client: Client=db::query_as("SELECT id,name,secret_digest IS NOT NULL AS confidential,enabled FROM authdock_clients WHERE id=?").bind(&id).fetch_optional(&a.db).await?.ok_or_else(missing)?;
    let uris: Vec<String> =
        db::query_scalar("SELECT uri FROM authdock_redirects WHERE client_id=? ORDER BY uri")
            .bind(&id)
            .fetch_all(&a.db)
            .await?;
    let users: Vec<(i64,String,bool,Option<i64>)> = db::query_as(
        "SELECT g.user_id,u.name,g.profile,g.granted_at FROM authdock_grants g JOIN users u ON u.id=g.user_id WHERE g.client_id=? ORDER BY u.name"
    ).bind(&id).fetch_all(&a.db).await?;
    Ok(Json(
        json!({"id":client.id,"name":client.name,"enabled":client.enabled,"confidential":client.confidential,"redirect_uris":uris,
            "grants":users.into_iter().map(|(user, name, profile, at)| json!({"id":user,"account":name,"scope":if profile {"openid profile"} else {"openid"},"granted_at":at})).collect::<Vec<_>>()
        }),
    ))
}

#[derive(Deserialize)]
struct Redirects {
    redirect_uris: Vec<String>,
}

// 修改回调时维护原有主体标识边界，并使仍依赖旧回调配置的授权码和令牌失效。
async fn update_redirects(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(q): Json<Redirects>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    account::admin(&a, &h).await?;
    if !(1..=16).contains(&q.redirect_uris.len()) {
        return Err(bad("请填写 1 至 16 个回调地址"));
    }
    let mut tx = a.db.write().await?;
    let sector: String = db::query_scalar("SELECT sector FROM authdock_clients WHERE id=?")
        .bind(&id)
        .fetch_optional(&mut tx)
        .await?
        .ok_or_else(missing)?;
    let mut addresses = BTreeSet::new();
    for uri in q.redirect_uris {
        if parse_redirect(&uri)?.host_str() != Some(sector.as_str()) {
            return Err(bad("回调必须沿用注册时的主机名"));
        }
        if !addresses.insert(uri) {
            return Err(bad("回调地址不能重复"));
        }
    }
    for statement in [
        "DELETE FROM authdock_requests WHERE client_id=?",
        "DELETE FROM authdock_codes WHERE client_id=?",
        "DELETE FROM authdock_access WHERE client_id=?",
        "DELETE FROM authdock_redirects WHERE client_id=?",
    ] {
        db::query(statement).bind(&id).execute(&mut tx).await?;
    }
    for uri in addresses {
        db::query("INSERT INTO authdock_redirects(client_id,uri) VALUES(?,?)")
            .bind(&id)
            .bind(uri)
            .execute(&mut tx)
            .await?;
    }
    tx.commit().await?;
    Ok(done())
}

#[derive(Deserialize)]
struct New {
    name: String,
    confidential: bool,
    redirect_uris: Vec<String>,
}
// 机密客户端的密钥只在生成时返回，数据库只保存摘要。
async fn create(State(a): State<App>, h: HeaderMap, Json(q): Json<New>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    account::admin(&a, &h).await?;
    let name = q.name.trim();
    if name.is_empty() || name.len() > 160 || name.chars().any(char::is_control) {
        return Err(bad("应用名称无效"));
    }
    if !(1..=16).contains(&q.redirect_uris.len()) {
        return Err(bad("请填写 1 至 16 个回调地址"));
    }
    let mut uris = BTreeSet::new();
    let mut sector: Option<String> = None;
    for uri in &q.redirect_uris {
        let url = parse_redirect(uri)?;
        let host = url.host_str().ok_or_else(internal)?;
        if sector.as_deref().is_some_and(|previous| previous != host) {
            return Err(bad("同一客户端的回调必须使用同一主机名"));
        }
        sector = Some(host.to_owned());
        if !uris.insert(uri) {
            return Err(bad("回调地址不能重复"));
        }
    }
    let id = token();
    let secret = q.confidential.then(token);
    let mut tx = a.db.write().await?;
    db::query("INSERT INTO authdock_clients(id,name,sector,secret_digest) VALUES(?,?,?,?)")
        .bind(&id)
        .bind(name)
        .bind(sector.ok_or_else(internal)?)
        .bind(secret.as_deref().map(digest))
        .execute(&mut tx)
        .await?;
    for uri in uris {
        db::query("INSERT INTO authdock_redirects(client_id,uri) VALUES(?,?)")
            .bind(&id)
            .bind(uri)
            .execute(&mut tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"client_id":id,"client_secret":secret})))
}
#[derive(Deserialize)]
struct ClientStatus {
    enabled: bool,
}
// 停用客户端时清除其授权与相关令牌，重新启用后不能复用。
async fn change_status(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(q): Json<ClientStatus>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    account::admin(&a, &h).await?;
    let mut tx = a.db.write().await?;
    if db::query("UPDATE authdock_clients SET enabled=? WHERE id=?")
        .bind(q.enabled)
        .bind(&id)
        .execute(&mut tx)
        .await?
        .rows_affected()
        == 0
    {
        return Err(missing());
    }
    if !q.enabled {
        for statement in [
            "DELETE FROM authdock_requests WHERE client_id=?",
            "DELETE FROM authdock_grants WHERE client_id=?",
        ] {
            db::query(statement).bind(&id).execute(&mut tx).await?;
        }
    }
    tx.commit().await?;
    Ok(done())
}
async fn rotate(State(a): State<App>, h: HeaderMap, Path(id): Path<String>) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    account::admin(&a, &h).await?;
    let mut tx = a.db.write().await?;
    let secret = token();
    if db::query(
        "UPDATE authdock_clients SET secret_digest=? WHERE id=? AND secret_digest IS NOT NULL",
    )
    .bind(digest(&secret))
    .bind(&id)
    .execute(&mut tx)
    .await?
    .rows_affected()
        == 0
    {
        return Err(bad("只有机密客户端可以轮换密钥"));
    }
    for statement in [
        "DELETE FROM authdock_requests WHERE client_id=?",
        "DELETE FROM authdock_codes WHERE client_id=?",
        "DELETE FROM authdock_access WHERE client_id=?",
    ] {
        db::query(statement).bind(&id).execute(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"client_id":id,"client_secret":secret})))
}
async fn grants(State(a): State<App>, h: HeaderMap, Path(id): Path<String>) -> Result<Json<Value>> {
    account::admin(&a, &h).await?;
    let rows:Vec<(i64,String,bool)>=db::query_as("SELECT g.user_id,u.name,g.profile FROM authdock_grants g JOIN users u ON u.id=g.user_id WHERE g.client_id=? AND u.active=1 ORDER BY u.name").bind(id).fetch_all(&a.db).await?;
    Ok(Json(
        json!({"grants":rows.into_iter().map(|(id,name,profile)|json!({"id":id,"name":name,"profile":profile})).collect::<Vec<_>>()}),
    ))
}
async fn revoke(
    State(a): State<App>,
    h: HeaderMap,
    Path((id, user)): Path<(String, i64)>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    account::admin(&a, &h).await?;
    remove_grant(&a, &id, user).await
}
// 已授权应用只查询当前会话所属账户，不允许由调用方指定其他账户。
async fn my_grants(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    let (user, _, _) = account::user(&a, &h).await?;
    let rows:Vec<(String,String,bool)>=db::query_as("SELECT g.client_id,c.name,g.profile FROM authdock_grants g JOIN authdock_clients c ON c.id=g.client_id WHERE g.user_id=? AND c.enabled=1 ORDER BY c.name").bind(user).fetch_all(&a.db).await?;
    Ok(Json(
        json!({"grants":rows.into_iter().map(|(id,name,profile)|json!({"id":id,"name":name,"profile":profile})).collect::<Vec<_>>()}),
    ))
}
/// 个人账户撤销自己的授权，不需要获得客户端管理权限。
pub(super) fn personal_routes() -> Router<App> {
    Router::new().route("/authdock-grants/{id}", delete(revoke_own))
}

async fn revoke_own_admin(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let user = account::admin(&a, &h).await?;
    remove_grant(&a, &id, user).await
}

async fn revoke_own(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (user, _, _) = account::user(&a, &h).await?;
    remove_grant(&a, &id, user).await
}
async fn remove_grant(a: &App, client: &str, user: i64) -> Result<Json<Value>> {
    db::query("DELETE FROM authdock_grants WHERE client_id=? AND user_id=?")
        .bind(client)
        .bind(user)
        .execute(&a.db)
        .await?;
    Ok(done())
}
