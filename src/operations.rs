//! 提供管理员可见的运行状态、结构化日志和操作审计，不采集请求正文。

use crate::db;
use crate::{
    account::{admin, user},
    api::*,
};
use axum::{
    Json, Router,
    extract::{OriginalUri, Query, Request, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::Next,
    response::Response,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/runtime", get(runtime))
        .route("/audit", get(audit_list))
        .route("/logs", get(log_list))
}

async fn runtime(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    admin(&a, &h).await?;
    let healthy = crate::healthy(&a).await;
    Ok(Json(json!({
        "origin":a.origin,"listen":a.listen_addr,"version":env!("CARGO_PKG_VERSION"),
        "status":if healthy {"ok"} else {"unavailable"},"data_dir":a.data_dir,"web_dir":a.web_dir,
        "http_mode":if a.secure {"https_proxy"} else {"localhost"},
        "database_engine":if matches!(&a.db, db::Pool::Sqlite(_)) {"sqlite"} else {"mysql"},
    })))
}

#[derive(Deserialize)]
struct AuditFilters {
    actor: Option<String>,
    result: Option<String>,
}
#[derive(Deserialize)]
struct LogFilters {
    level: Option<String>,
    component: Option<String>,
    q: Option<String>,
    since: Option<i64>,
    before_at: Option<i64>,
    before_id: Option<i64>,
    limit: Option<i64>,
}
#[derive(Serialize, sqlx::FromRow)]
struct Audit {
    id: i64,
    at: i64,
    actor: String,
    action: String,
    target: String,
    result: String,
    detail: String,
}
db::mysql_rows::mysql_record!(Audit {
    id,
    at,
    actor,
    action,
    target,
    result,
    detail
});

#[derive(Serialize, sqlx::FromRow)]
struct Log {
    id: i64,
    at: i64,
    level: String,
    component: String,
    summary: String,
    detail: String,
    delivery_id: Option<i64>,
}

db::mysql_rows::mysql_record!(Log {
    id,
    at,
    level,
    component,
    summary,
    detail,
    delivery_id
});

async fn audit_list(
    State(a): State<App>,
    h: HeaderMap,
    Query(q): Query<AuditFilters>,
) -> Result<Json<Vec<Audit>>> {
    admin(&a, &h).await?;
    if q.actor.as_ref().is_some_and(|word| word.len() > 160)
        || !matches!(q.result.as_deref(), None | Some("success" | "failure"))
    {
        return Err(bad("无效的审计筛选条件"));
    }
    Ok(Json(
        db::query_as(
            "SELECT id,at,actor,action,target,result,detail FROM audit_records
         WHERE (? IS NULL OR INSTR(actor,?)>0) AND (? IS NULL OR result=?)
         ORDER BY id DESC LIMIT 50",
        )
        .bind(&q.actor)
        .bind(&q.actor)
        .bind(&q.result)
        .bind(&q.result)
        .fetch_all(&a.db)
        .await?,
    ))
}
// 分页使用时间与记录 ID 的复合游标，同一秒内的多个事件也保持稳定顺序。
async fn log_list(
    State(a): State<App>,
    h: HeaderMap,
    Query(q): Query<LogFilters>,
) -> Result<Json<Vec<Log>>> {
    admin(&a, &h).await?;
    let term =
        q.q.as_deref()
            .map(str::trim)
            .filter(|term| !term.is_empty());
    let limit = q.limit.unwrap_or(50);
    if !matches!(
        q.level.as_deref(),
        None | Some("info" | "warning" | "error")
    ) || !matches!(
        q.component.as_deref(),
        None | Some("service" | "notifications")
    ) || term
        .is_some_and(|term| term.chars().count() > 120 || term.chars().any(char::is_control))
        || q.since.is_some_and(|at| at < 0)
        || !matches!(
            (q.before_at, q.before_id),
            (None, None) | (Some(0..), Some(1..))
        )
        || !(1..=100).contains(&limit)
    {
        return Err(bad("无效的日志筛选条件"));
    }
    Ok(Json(
        db::query_as(
            "SELECT id,at,level,component,summary,detail,delivery_id FROM system_records
             WHERE (? IS NULL OR level=?) AND (? IS NULL OR component=?)
               AND at>=?
               AND (at<? OR (at=? AND id<?))
               AND (? IS NULL OR INSTR(LOWER(summary),LOWER(?))>0 OR INSTR(LOWER(detail),LOWER(?))>0)
             ORDER BY at DESC,id DESC LIMIT ?",
        )
        .bind(&q.level)
        .bind(&q.level)
        .bind(&q.component)
        .bind(&q.component)
        .bind(q.since.unwrap_or(0))
        .bind(q.before_at.unwrap_or(i64::MAX))
        .bind(q.before_at.unwrap_or(i64::MAX))
        .bind(q.before_id.unwrap_or(i64::MAX))
        .bind(term)
        .bind(term)
        .bind(term)
        .bind(limit)
        .fetch_all(&a.db)
        .await?,
    ))
}

/// 记录业务操作结果。审计库不可用时只在服务日志报告写入失败。
pub async fn audit(a: &App, actor: &str, action: &str, target: &str, result: &str, detail: &str) {
    if db::query(
        "INSERT INTO audit_records(at,actor,action,target,result,detail) VALUES (?,?,?,?,?,?)",
    )
    .bind(db::now())
    .bind(actor)
    .bind(action)
    .bind(target)
    .bind(result)
    .bind(detail)
    .execute(&a.db)
    .await
    .is_err()
    {
        tracing::warn!("Unable to write audit record");
    }
}

/// 保存供日志界面查询的脱敏事件，可关联具体通知投递。
pub async fn log(
    a: &App,
    level: &str,
    component: &str,
    summary: &str,
    detail: &str,
    delivery: Option<i64>,
) {
    if db::query(
        "INSERT INTO system_records(at,level,component,summary,detail,delivery_id) VALUES (?,?,?,?,?,?)",
    )
    .bind(db::now())
    .bind(level)
    .bind(component)
    .bind(summary)
    .bind(detail)
    .bind(delivery)
    .execute(&a.db)
    .await
    .is_err()
    {
        tracing::warn!("Unable to write structured system record");
    }
}

// 只识别明确支持的管理操作，审计对象由固定规则构造而非拼接原始请求路径。
fn safe_route(method: &Method, path: &str) -> Option<(&'static str, String)> {
    let parts: Vec<_> = path.split('/').collect();
    let label = match parts.as_slice() {
        ["", "api", "system", "notifications", name]
        | ["", "api", "system", "notifications", name, "test"]
            if matches!(*name, "bark" | "webhook" | "smtp") =>
        {
            match *name {
                "bark" => "Bark",
                "smtp" => "SMTP",
                _ => "HTTPS Webhook",
            }
            .to_owned()
        }
        _ => String::new(),
    };
    let event = match (method, parts.as_slice()) {
        (&Method::PUT, ["", "api", "system", "notifications", _]) if !label.is_empty() => {
            ("保存通知设置", label)
        }
        (&Method::POST, ["", "api", "system", "notifications", _, "test"]) if !label.is_empty() => {
            ("测试通知", label)
        }
        (
            &Method::POST,
            [
                "",
                "api",
                "system",
                "notifications",
                "deliveries",
                id,
                "retry",
            ],
        ) => ("重试通知", format!("投递 #{}", id.parse::<i64>().ok()?)),
        (&Method::PUT, ["", "api", "system", "notifications", "preferences"]) => {
            ("更新通知总开关", "系统通知".into())
        }
        (&Method::PUT, ["", "api", "system", "apps", "filedock"]) => {
            ("保存应用设置", "FileDock".into())
        }
        (&Method::PUT, ["", "api", "system", "apps", "authdock"]) => {
            ("保存应用设置", "AuthDock".into())
        }
        (&Method::PUT, ["", "api", "system", "upgrade"]) => ("保存升级设置", "软件升级".into()),
        (&Method::POST, ["", "api", "system", "upgrade", "install"]) => {
            ("提交仓库升级", "软件升级".into())
        }
        (&Method::POST, ["", "api", "system", "upgrade", "upload"]) => {
            ("提交本地安装包升级", "软件升级".into())
        }
        (&Method::POST, ["", "api", "account", "users"]) => ("邀请人员", "系统用户".into()),
        (&Method::POST, ["", "api", "files", "settings"]) => ("更新公开分发", "FileDock".into()),
        (&Method::POST, ["", "api", "files", "upload"]) => ("保存文件", "FileDock".into()),
        (&Method::POST, ["", "api", "files"]) => ("创建目录", "FileDock".into()),
        (&Method::PATCH, ["", "api", "files", id]) => ("更新文件", safe_id("文件", id)?),
        (&Method::DELETE, ["", "api", "files", id]) => ("删除文件", safe_id("文件", id)?),
        (&Method::POST, ["", "api", "authdock", "clients"]) => ("注册应用", "AuthDock".into()),
        (&Method::POST, ["", "api", "authdock", "clients", id, "rotate"]) => {
            ("轮换客户端密钥", safe_id("应用", id)?)
        }
        (&Method::PATCH | &Method::POST, ["", "api", "authdock", "clients", id]) => {
            ("更新应用配置", safe_id("应用", id)?)
        }
        (&Method::DELETE, ["", "api", "authdock", "clients", id, "grants", _]) => {
            ("撤销应用授权", safe_id("应用", id)?)
        }
        _ => return None,
    };
    Some(event)
}

fn safe_id(label: &str, raw: &str) -> Option<String> {
    (raw.len() == 64 && raw.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| format!("{label} {}", &raw[..12]))
}

/// 处理请求前确认操作者，处理后用实际 HTTP 结果写审计，不读取请求或响应正文。
pub async fn record_request(State(a): State<App>, request: Request, next: Next) -> Response {
    let path = request
        .extensions()
        .get::<OriginalUri>()
        .map_or(request.uri().path(), |uri| uri.0.path());
    let target = safe_route(request.method(), path);
    let actor = match target {
        Some(_) => user(&a, request.headers()).await.ok().map(|value| value.1),
        None => None,
    };
    let response = next.run(request).await;
    if let (Some((action, target)), Some(actor)) = (target, actor) {
        let status: StatusCode = response.status();
        let outcome = if status.is_success() {
            "success"
        } else {
            "failure"
        };
        audit(
            &a,
            &actor,
            action,
            &target,
            outcome,
            &format!("服务响应 HTTP {}", status.as_u16()),
        )
        .await;
    }
    response
}
