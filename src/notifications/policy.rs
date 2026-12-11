use crate::{api::*, db};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub enum Event {
    FileSaved,
    AuthGranted,
}

impl Event {
    pub fn name(self) -> &'static str {
        match self {
            Self::FileSaved => "file_saved",
            Self::AuthGranted => "auth_granted",
        }
    }

    fn channel_queries(self) -> (&'static str, &'static str) {
        match self {
            Self::FileSaved => (
                "SELECT name,enabled,file_saved FROM notification_channels ORDER BY name",
                "UPDATE notification_channels SET file_saved=? WHERE name=?",
            ),
            Self::AuthGranted => (
                "SELECT name,enabled,auth_granted FROM notification_channels ORDER BY name",
                "UPDATE notification_channels SET auth_granted=? WHERE name=?",
            ),
        }
    }
}

// Test sends bypass only application routing. Normal deliveries must satisfy
// the system toggle, channel availability, application permission and event route.
pub(super) const CAN_DELIVER: &str = "EXISTS (
    SELECT 1 FROM notification_channels c
    JOIN notification_preferences p ON p.id=1
    LEFT JOIN notification_event_preferences e ON e.event=d.event
    WHERE c.name=d.channel AND c.enabled=1 AND p.enabled=1
    AND (d.test=1 OR (
        e.app_allowed=1 AND e.event_enabled=1 AND
        CASE d.event WHEN 'file_saved' THEN c.file_saved
            WHEN 'auth_granted' THEN c.auth_granted ELSE 0 END=1
    ))
)";

pub async fn system_enabled<'e>(exec: impl Into<db::Executor<'e>>) -> Result<bool> {
    Ok(
        db::query_scalar("SELECT enabled FROM notification_preferences WHERE id=1")
            .fetch_one(exec)
            .await?,
    )
}

pub(super) async fn cancel_pending(tx: &mut db::Transaction) -> Result<()> {
    let sql = format!(
        "UPDATE deliveries AS d SET status='cancelled' WHERE d.status='pending' AND NOT {CAN_DELIVER}"
    );
    db::query(&sql).execute(tx).await?;
    Ok(())
}

#[derive(Serialize)]
pub struct AppChannel {
    name: String,
    enabled: bool,
    subscribed: bool,
}

#[derive(Serialize)]
pub struct AppNotifications {
    app_allowed: bool,
    event_enabled: bool,
    system_enabled: bool,
    channels: Vec<AppChannel>,
}

pub async fn application(
    tx: &mut db::Transaction,
    event: Event,
    reveal_channels: bool,
) -> Result<AppNotifications> {
    let (app_allowed, event_enabled) = db::query_as(
        "SELECT app_allowed,event_enabled FROM notification_event_preferences WHERE event=?",
    )
    .bind(event.name())
    .fetch_one(&mut *tx)
    .await?;
    let system_enabled = system_enabled(&mut *tx).await?;
    let channels: Vec<(String, bool, bool)> = if reveal_channels {
        db::query_as(event.channel_queries().0)
            .fetch_all(tx)
            .await?
    } else {
        Vec::new()
    };
    Ok(AppNotifications {
        app_allowed,
        event_enabled,
        system_enabled,
        channels: channels
            .into_iter()
            .map(|(name, enabled, subscribed)| AppChannel {
                name,
                enabled,
                subscribed,
            })
            .collect(),
    })
}

pub async fn update_application(
    tx: &mut db::Transaction,
    event: Event,
    allowed: bool,
    event_enabled: bool,
    channels: Vec<String>,
) -> Result<()> {
    let selected: BTreeSet<_> = channels.into_iter().collect();
    let (read, update) = event.channel_queries();
    let configured: Vec<(String, bool, bool)> = db::query_as(read).fetch_all(&mut *tx).await?;
    if selected
        .iter()
        .any(|id| !configured.iter().any(|(name, _, _)| name == id))
    {
        return Err(bad("选中的通知通道未配置，请刷新设置"));
    }
    db::query(
        "UPDATE notification_event_preferences SET app_allowed=?,event_enabled=? WHERE event=?",
    )
    .bind(allowed)
    .bind(event_enabled)
    .bind(event.name())
    .execute(&mut *tx)
    .await?;
    for (name, _, subscribed) in configured {
        let enabled = selected.contains(&name);
        if enabled != subscribed {
            db::query(update)
                .bind(enabled)
                .bind(name)
                .execute(&mut *tx)
                .await?;
        }
    }
    cancel_pending(tx).await
}
