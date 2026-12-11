ALTER TABLE file_settings ADD COLUMN quota_mib INTEGER NOT NULL DEFAULT 512
    CHECK (quota_mib BETWEEN 1 AND 1048576);

CREATE TABLE notification_preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    enabled INTEGER NOT NULL CHECK (enabled IN (0,1))
);
INSERT INTO notification_preferences VALUES (1,1);

CREATE TABLE notification_event_preferences (
    event TEXT PRIMARY KEY CHECK (event IN ('file_saved','auth_granted')),
    app_allowed INTEGER NOT NULL CHECK (app_allowed IN (0,1)),
    event_enabled INTEGER NOT NULL CHECK (event_enabled IN (0,1))
);
INSERT INTO notification_event_preferences VALUES ('file_saved',1,1), ('auth_granted',1,1);
