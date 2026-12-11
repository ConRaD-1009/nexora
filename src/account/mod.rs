//! 处理实例首装、账户认证、会话和成员管理。应用授权管理与个人授权分开鉴权。

use crate::db;
pub(crate) mod passkeys;
use crate::api::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, header},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use totp_rs::{Algorithm, Secret, TOTP};

const TTL: i64 = 43200;
static HASH_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
pub fn routes() -> Router<App> {
    Router::new()
        .merge(passkeys::routes())
        .merge(crate::tools::authdock::personal_routes())
        .route("/setup", get(status).post(enroll))
        .route("/setup/verify", post(verify_setup))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/password", post(change_password))
        .route("/mfa", post(mfa_start).put(mfa_enable))
        .route("/sessions", get(sessions))
        .route("/sessions/revoke", post(revoke))
        .route("/sessions/{id}", axum::routing::delete(revoke_session))
        .route("/users", get(users).post(invite))
        .route("/users/{id}", post(manage))
}

/// 无账户时准备首装码；已有账户时清理残留的首装码文件。
pub async fn bootstrap(app: &App) -> Result<()> {
    if db::query_scalar::<i64>("SELECT count(*) FROM users")
        .fetch_one(&app.db)
        .await?
        != 0
    {
        clear_setup_file(app);
        return Ok(());
    }
    let code = token();
    let mut tx = app.db.write().await?;
    db::query("DELETE FROM enrollment WHERE user_id IS NULL")
        .execute(&mut tx)
        .await?;
    db::query("INSERT INTO enrollment(digest,user_id,expires) VALUES (?,NULL,?)")
        .bind(digest(&code))
        .bind(db::now() + 900)
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    use std::io::Write;
    let tmp = app.setup_file.with_file_name("setup-code.tmp");
    if tmp.try_exists()? {
        std::fs::remove_file(&tmp)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    writeln!(file, "{code}")?;
    file.sync_all()?;
    drop(file);
    if app.setup_file.try_exists()? {
        std::fs::remove_file(&app.setup_file)?;
    }
    std::fs::rename(tmp, &app.setup_file)?;
    tracing::info!(path = %app.setup_file.display(), "Initial setup code is available for 15 minutes");
    Ok(())
}

fn clear_setup_file(app: &App) {
    if let Err(e) = std::fs::remove_file(&app.setup_file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("Unable to remove consumed setup code file");
    }
}

pub(super) fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|pair| pair.trim().strip_prefix("nexora_session="))
}
pub(super) fn set_cookie(app: &App, value: &str, age: i64) -> Result<HeaderMap> {
    let mut h = HeaderMap::new();
    h.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "nexora_session={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{}",
            if app.secure { "; Secure" } else { "" }
        ))
        .map_err(|_| internal())?,
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(h)
}
pub type User = (i64, String, String);
/// 将 Cookie 中的会话令牌转换为数据库查询使用的摘要。
pub fn session_digest(h: &HeaderMap) -> Option<String> {
    cookie(h).map(digest)
}
/// 只返回未过期且所属账户仍启用的会话，可在业务事务内重复校验。
pub async fn session<'e>(db: impl Into<db::Executor<'e>>, sid: &str) -> Result<Option<User>> {
    Ok(db::query_as("SELECT u.id,u.name,u.role FROM users u JOIN sessions s ON s.user_id=u.id WHERE s.digest=? AND s.expires>? AND u.active=1")
        .bind(sid).bind(db::now()).fetch_optional(db).await?)
}
pub async fn user(app: &App, h: &HeaderMap) -> Result<User> {
    session(&app.db, &session_digest(h).ok_or_else(denied)?)
        .await?
        .ok_or_else(denied)
}
/// 在有效会话的基础上校验管理角色，不信任前端传入的权限。
pub async fn admin(app: &App, h: &HeaderMap) -> Result<i64> {
    let (id, _, role) = user(app, h).await?;
    if role != "admin" {
        return Err(Error(axum::http::StatusCode::FORBIDDEN, "需要管理员权限"));
    }
    Ok(id)
}
async fn status(State(a): State<App>) -> Result<Json<Value>> {
    let count: i64 = db::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&a.db)
        .await?;
    Ok(Json(json!({"setup_required":count==0})))
}
#[derive(Deserialize)]
struct SetupCheck {
    code: String,
}
async fn verify_setup(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<SetupCheck>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (complete, expires): (bool, Option<i64>) = db::query_as(
        "SELECT EXISTS(SELECT 1 FROM users), (SELECT expires FROM enrollment WHERE digest=? AND user_id IS NULL)"
    ).bind(digest(&q.code)).fetch_one(&a.db).await?;
    Ok(Json(
        json!({"status":if complete {"complete"} else {match expires {
            Some(n) if n > db::now() => "valid",
            Some(_) => "expired",
            None => "invalid",
        }}}),
    ))
}
pub(super) fn name(s: &str) -> Result<&str> {
    let s = s.trim();
    if s.is_empty() || s.len() > 80 || s.contains(':') || s.chars().any(char::is_control) {
        return Err(bad("用户名无效"));
    }
    Ok(s)
}
fn busy() -> Error {
    Error(
        axum::http::StatusCode::TOO_MANY_REQUESTS,
        "登录尝试过多，请稍后重试",
    )
}
// 将内存密集的 Argon2 移到阻塞线程，并限制并发计算量。
async fn hash(password: String) -> Result<String> {
    if !(12..=256).contains(&password.len()) {
        return Err(bad("密码需为 12 到 256 字节"));
    }
    let slot = HASH_SLOTS.try_acquire().map_err(|_| busy())?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        Argon2::default()
            .hash_password(
                password.as_bytes(),
                &SaltString::generate(&mut rand::rngs::OsRng),
            )
            .map(|h| h.to_string())
            .map_err(|_| internal())
    })
    .await
    .map_err(|_| internal())?
}
#[derive(Deserialize)]
struct Enrollment {
    code: String,
    name: Option<String>,
    password: String,
}
async fn enroll(
    State(a): State<App>,
    h: HeaderMap,
    Json(input): Json<Enrollment>,
) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    let code = digest(&input.code);
    if !db::query_scalar::<bool>(
        "SELECT EXISTS(SELECT 1 FROM enrollment WHERE digest=? AND expires>?)",
    )
    .bind(&code)
    .bind(db::now())
    .fetch_one(&a.db)
    .await?
    {
        return Err(denied());
    }
    let password = hash(input.password).await?;
    let mut tx = a.db.write().await?;
    // 哈希计算结束后在写事务中重新核对并消费一次性代码，避免同一代码被重复使用。
    let (target,): (Option<i64>,) =
        db::query_as("SELECT user_id FROM enrollment WHERE digest=? AND expires>?")
            .bind(&code)
            .bind(db::now())
            .fetch_optional(&mut tx)
            .await?
            .ok_or_else(denied)?;
    db::query("DELETE FROM enrollment WHERE digest=?")
        .bind(code)
        .execute(&mut tx)
        .await?;
    if let Some(id) = target {
        if db::query("UPDATE users SET password=? WHERE id=? AND active=1")
            .bind(password)
            .bind(id)
            .execute(&mut tx)
            .await?
            .rows_affected()
            != 1
        {
            return Err(denied());
        }
        tx.commit().await?;
        return Ok((HeaderMap::new(), done()));
    }
    let count: i64 = db::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&mut tx)
        .await?;
    if count != 0 {
        return Err(denied());
    }
    let id = db::query("INSERT INTO users(name,role,password) VALUES (?,'admin',?)")
        .bind(name(input.name.as_deref().unwrap_or_default())?)
        .bind(password)
        .execute(&mut tx)
        .await?
        .insert_id()?;
    let raw = token();
    db::query("INSERT INTO sessions(digest,user_id,expires) VALUES (?,?,?)")
        .bind(digest(&raw))
        .bind(id)
        .bind(db::now() + TTL)
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    clear_setup_file(&a);
    Ok((set_cookie(&a, &raw, TTL)?, done()))
}
#[derive(Deserialize)]
struct Login {
    name: String,
    password: String,
    code: Option<String>,
}
fn otp(secret: &str, account: &str) -> Result<TOTP> {
    TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        Secret::Encoded(secret.to_owned())
            .to_bytes()
            .map_err(|_| internal())?,
        Some("Nexora".into()),
        account.into(),
    )
    .map_err(|_| internal())
}
fn otp_step(t: &TOTP, code: &str) -> Result<Option<i64>> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| internal())?
        .as_secs()
        / 30;
    Ok((now.saturating_sub(1)..=now + 1)
        .find(|step| t.generate(step * 30) == code)
        .map(|s| s as i64))
}
async fn login(
    State(a): State<App>,
    h: HeaderMap,
    Json(input): Json<Login>,
) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    if input.password.len() > 256 {
        return Err(denied());
    }
    let (id, pw, secret): (i64, String, Option<String>) = db::query_as(
        "SELECT id,password,totp FROM users WHERE name=? AND active=1 AND password IS NOT NULL",
    )
    .bind(name(&input.name)?)
    .fetch_optional(&a.db)
    .await?
    .ok_or_else(denied)?;
    let current = pw.clone();
    check_password(&a, id, pw, input.password).await?;
    // 告知前端继续第二步验证，不创建仅通过密码验证的会话。
    if secret.is_some() && input.code.is_none() {
        return Ok((HeaderMap::new(), Json(json!({"mfa_required":true}))));
    }
    let mut tx = a.db.write().await?;
    let raw = token();
    // 再次核对密码摘要和二步验证配置，避免在验证期间更改凭据后仍签发会话。
    if db::query_dialect("INSERT INTO sessions SELECT ?,id,? FROM users WHERE id=? AND active=1 AND password=? AND totp IS ?", "INSERT INTO sessions SELECT ?,id,? FROM users WHERE id=? AND active=1 AND CAST(password AS BINARY)=? AND CAST(totp AS BINARY) <=> ?").bind(digest(&raw)).bind(db::now()+TTL).bind(id).bind(current).bind(&secret).execute(&mut tx).await?.rows_affected()!=1 {return Err(denied());}
    if let Some(secret) = secret {
        let code = input.code.as_deref().ok_or_else(denied)?;
        let secret = String::from_utf8(crate::secrets::open(
            &a.key,
            &format!("totp:{id}"),
            &secret,
        )?)
        .map_err(|_| internal())?;
        // TOTP 时间步不能复用；备用恢复码则在成功验证时删除。
        let used = if let Some(step) = otp_step(&otp(&secret, &input.name)?, code)? {
            db::query("UPDATE users SET last_totp_step=? WHERE id=? AND last_totp_step<?")
                .bind(step)
                .bind(id)
                .bind(step)
                .execute(&mut tx)
                .await?
                .rows_affected()
        } else {
            db::query("DELETE FROM recovery_codes WHERE user_id=? AND digest=?")
                .bind(id)
                .bind(digest(code))
                .execute(&mut tx)
                .await?
                .rows_affected()
        };
        if used != 1 {
            return Err(denied());
        }
    }
    db::query("DELETE FROM login_attempts WHERE user_id=?")
        .bind(id)
        .execute(&mut tx)
        .await?;
    db::query("DELETE FROM sessions WHERE expires<=?")
        .bind(db::now())
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    Ok((set_cookie(&a, &raw, TTL)?, done()))
}
/// 在运行 Argon2 前登记登录尝试，计算哈希时不持有数据库写锁。
async fn reserve_login_attempt(a: &App, id: i64) -> Result<()> {
    let mut tx = a.db.write().await?;
    let previous: Option<(i64, i64)> =
        db::query_as("SELECT attempts,expires-? FROM login_attempts WHERE user_id=?")
            .bind(db::now())
            .bind(id)
            .fetch_optional(&mut tx)
            .await?;
    match previous {
        None => {
            db::query("INSERT INTO login_attempts VALUES (?,1,?)")
                .bind(id)
                .bind(db::now() + 300)
                .execute(&mut tx)
                .await?;
        }
        Some((_, remaining)) if remaining <= 0 => {
            db::query("UPDATE login_attempts SET attempts=1,expires=? WHERE user_id=?")
                .bind(db::now() + 300)
                .bind(id)
                .execute(&mut tx)
                .await?;
        }
        Some((attempts, _)) if attempts >= 10 => return Err(busy()),
        Some(_) => {
            db::query("UPDATE login_attempts SET attempts=attempts+1 WHERE user_id=?")
                .bind(id)
                .execute(&mut tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn check_password(a: &App, id: i64, pw: String, password: String) -> Result<()> {
    if password.len() > 256 {
        return Err(denied());
    }
    let slot = HASH_SLOTS.try_acquire().map_err(|_| busy())?;
    reserve_login_attempt(a, id).await?;
    let verified = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        PasswordHash::new(&pw).is_ok_and(|hash| {
            Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        })
    })
    .await
    .map_err(|_| internal())?;
    if !verified {
        return Err(denied());
    }
    Ok(())
}
#[derive(Deserialize)]
struct ChangePassword {
    current: String,
    replacement: String,
}

async fn change_password(
    State(a): State<App>,
    h: HeaderMap,
    Json(q): Json<ChangePassword>,
) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    let (id, _, _) = user(&a, &h).await?;
    let stored: String = db::query_scalar(
        "SELECT password FROM users WHERE id=? AND active=1 AND password IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(&a.db)
    .await?
    .ok_or_else(denied)?;
    check_password(&a, id, stored.clone(), q.current).await?;
    let replacement = hash(q.replacement).await?;
    let mut tx = a.db.write().await?;
    if db::query("UPDATE users SET password=? WHERE id=? AND password=? AND active=1 AND EXISTS(SELECT 1 FROM sessions WHERE user_id=? AND digest=? AND expires>?)").bind(replacement).bind(id).bind(stored).bind(id).bind(digest(cookie(&h).ok_or_else(denied)?)).bind(db::now()).execute(&mut tx).await?.rows_affected()!=1 {return Err(denied());}
    db::query("DELETE FROM sessions WHERE user_id=?")
        .bind(id)
        .execute(&mut tx)
        .await?;
    db::query("DELETE FROM login_attempts WHERE user_id=?")
        .bind(id)
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    Ok((set_cookie(&a, "", 0)?, done()))
}

async fn logout(State(a): State<App>, h: HeaderMap) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    if let Some(raw) = cookie(&h) {
        db::query("DELETE FROM sessions WHERE digest=?")
            .bind(digest(raw))
            .execute(&a.db)
            .await?;
    }
    Ok((set_cookie(&a, "", 0)?, done()))
}
async fn me(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    let (id, name, role) = user(&a, &h).await?;
    let mfa: bool = db::query_scalar("SELECT totp IS NOT NULL FROM users WHERE id=?")
        .bind(id)
        .fetch_one(&a.db)
        .await?;
    Ok(Json(json!({"id":id,"name":name,"role":role,"mfa":mfa})))
}
async fn revoke(State(a): State<App>, h: HeaderMap) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    let (id, _, _) = user(&a, &h).await?;
    db::query("DELETE FROM sessions WHERE user_id=?")
        .bind(id)
        .execute(&a.db)
        .await?;
    Ok((set_cookie(&a, "", 0)?, done()))
}
// 对外提供会话列表 ID，而不是直接返回数据库中用于认证查找的摘要。
fn session_id(stored: &str) -> String {
    digest(&format!("nexora-session-view:{stored}"))
}
async fn sessions(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    let (id, _, _) = user(&a, &h).await?;
    let current = session_digest(&h).ok_or_else(denied)?;
    let rows: Vec<(String,i64)> = db::query_as(
        "SELECT digest,expires FROM sessions WHERE user_id=? AND expires>? ORDER BY (digest=?) DESC,expires DESC,digest"
    ).bind(id).bind(db::now()).bind(&current).fetch_all(&a.db).await?;
    Ok(Json(json!(rows.into_iter().map(|(stored,expiry)| json!({"id":session_id(&stored),"current":stored==current,"expires_at":expiry})).collect::<Vec<_>>())))
}
async fn revoke_session(
    State(a): State<App>,
    h: HeaderMap,
    Path(target): Path<String>,
) -> Result<(HeaderMap, Json<Value>)> {
    same_origin(&a, &h)?;
    let current = session_digest(&h).ok_or_else(denied)?;
    let mut tx = a.db.write().await?;
    let (id, _, _) = session(&mut tx, &current).await?.ok_or_else(denied)?;
    let rows: Vec<String> =
        db::query_scalar("SELECT digest FROM sessions WHERE user_id=? AND expires>?")
            .bind(id)
            .bind(db::now())
            .fetch_all(&mut tx)
            .await?;
    let stored = rows
        .into_iter()
        .find(|row| session_id(row) == target)
        .ok_or_else(missing)?;
    if db::query("DELETE FROM sessions WHERE user_id=? AND digest=?")
        .bind(id)
        .bind(&stored)
        .execute(&mut tx)
        .await?
        .rows_affected()
        != 1
    {
        return Err(missing());
    }
    tx.commit().await?;
    let revoked_current = stored == current;
    let headers = if revoked_current {
        set_cookie(&a, "", 0)?
    } else {
        HeaderMap::new()
    };
    Ok((headers, Json(json!({"revoked_current":revoked_current}))))
}
async fn users(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    admin(&a, &h).await?;
    let rows: Vec<(i64, String, String, bool, bool)> =
        db::query_as("SELECT id,name,role,active,password IS NOT NULL FROM users ORDER BY id")
            .fetch_all(&a.db)
            .await?;
    Ok(Json(json!(
        rows.into_iter()
            .map(
                |(id, name, role, active, has_password)| json!({"id":id,"name":name,"role":role,"active":active,"has_password":has_password})
            )
            .collect::<Vec<_>>()
    )))
}
// 同一成员只保留最新的一次性邀请或重置码。
async fn issue(tx: &mut db::Transaction, id: i64) -> Result<String> {
    let code = token();
    db::query("DELETE FROM enrollment WHERE user_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    db::query("INSERT INTO enrollment(digest,user_id,expires) VALUES (?,?,?)")
        .bind(digest(&code))
        .bind(id)
        .bind(db::now() + 86400)
        .execute(&mut *tx)
        .await?;
    Ok(code)
}
#[derive(Deserialize)]
struct Invite {
    name: String,
}
async fn invite(
    State(a): State<App>,
    h: HeaderMap,
    Json(input): Json<Invite>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    admin(&a, &h).await?;
    let mut tx = a.db.write().await?;
    let id = db::query("INSERT INTO users(name,role) VALUES (?,'member')")
        .bind(name(&input.name)?)
        .execute(&mut tx)
        .await?
        .insert_id()?;
    let code = issue(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(json!({"code":code})))
}
#[derive(Deserialize)]
struct Manage {
    action: String,
}
async fn manage(
    State(a): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<Manage>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let actor = admin(&a, &h).await?;
    if actor == id {
        return Err(bad("不能在此停用或重置当前管理员"));
    }
    let (_, account, _) = user(&a, &h).await?;
    let target = format!("用户 #{id}");
    if input.action == "revoke_sessions" {
        let mut tx = a.db.write().await?;
        if !db::query_scalar::<bool>(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND role='member')",
        )
        .bind(id)
        .fetch_one(&mut tx)
        .await?
        {
            return Err(missing());
        }
        let count = db::query("DELETE FROM sessions WHERE user_id=? AND expires>?")
            .bind(id)
            .bind(db::now())
            .execute(&mut tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        crate::operations::audit(
            &a,
            &account,
            "撤销成员会话",
            &target,
            "success",
            &format!("已撤销 {count} 个会话。"),
        )
        .await;
        return Ok(Json(json!({"revoked":count})));
    }
    let reset = match input.action.as_str() {
        "reset" => true,
        "disable" => false,
        _ => return Err(bad("未知操作")),
    };
    let mut tx = a.db.write().await?;
    if db::query("UPDATE users SET active=?,password=NULL,totp=NULL,last_totp_step=-1 WHERE id=? AND role='member'").bind(reset).bind(id).execute(&mut tx).await?.rows_affected()!=1 {return Err(missing());}
    // 随停用或重置清除原账户的登录材料和授权，使旧登录方式失效。
    for query in [
        "DELETE FROM sessions WHERE user_id=?",
        "DELETE FROM enrollment WHERE user_id=?",
        "DELETE FROM recovery_codes WHERE user_id=?",
        "DELETE FROM passkeys WHERE user_id=?",
        "DELETE FROM login_attempts WHERE user_id=?",
        "DELETE FROM authdock_grants WHERE user_id=?",
    ] {
        db::query(query).bind(id).execute(&mut tx).await?;
    }
    let result = if reset {
        Json(json!({"code":issue(&mut tx,id).await?}))
    } else {
        done()
    };
    tx.commit().await?;
    crate::operations::audit(
        &a,
        &account,
        if reset {
            "重置成员"
        } else {
            "停用成员"
        },
        &target,
        "success",
        "登录凭据、会话和应用授权已清除。",
    )
    .await;
    Ok(result)
}
async fn mfa_start(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (_, name, _) = user(&a, &h).await?;
    let secret = Secret::generate_secret().to_encoded().to_string();
    let uri = otp(&secret, &name)?.get_url();
    Ok(Json(json!({"secret":secret,"uri":uri})))
}
#[derive(Deserialize)]
struct Mfa {
    secret: String,
    code: String,
}
async fn mfa_enable(
    State(a): State<App>,
    h: HeaderMap,
    Json(input): Json<Mfa>,
) -> Result<Json<Value>> {
    same_origin(&a, &h)?;
    let (id, name, _) = user(&a, &h).await?;
    if input.secret.len() != 32
        || !input
            .secret
            .bytes()
            .all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b))
    {
        return Err(bad("密钥无效"));
    }
    let step = otp_step(&otp(&input.secret, &name)?, &input.code)?.ok_or_else(denied)?;
    let mut tx = a.db.write().await?;
    if db::query(
        "UPDATE users SET totp=?,last_totp_step=? WHERE id=? AND totp IS NULL AND active=1",
    )
    .bind(crate::secrets::seal(
        &a.key,
        &format!("totp:{id}"),
        input.secret.as_bytes(),
    )?)
    .bind(step)
    .bind(id)
    .execute(&mut tx)
    .await?
    .rows_affected()
        != 1
    {
        return Err(bad("已启用二步验证"));
    }
    let mut codes = vec![];
    for _ in 0..8 {
        let code = token()[..20].to_owned();
        db::query("INSERT INTO recovery_codes VALUES (?,?)")
            .bind(digest(&code))
            .bind(id)
            .execute(&mut tx)
            .await?;
        codes.push(code);
    }
    db::query("DELETE FROM sessions WHERE user_id=? AND digest<>?")
        .bind(id)
        .bind(digest(cookie(&h).ok_or_else(denied)?))
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({"codes":codes})))
}
