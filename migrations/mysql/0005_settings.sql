ALTER TABLE file_settings ADD COLUMN quota_mib BIGINT NOT NULL DEFAULT 512
    CHECK (quota_mib BETWEEN 1 AND 1048576);

CREATE TABLE notification_preferences (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    enabled BOOLEAN NOT NULL CHECK (enabled IN (0,1))
) ENGINE=InnoDB;
INSERT INTO notification_preferences VALUES (1,1);

CREATE TABLE notification_event_preferences (
    event VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY
        CHECK (event IN ('file_saved','auth_granted')),
    app_allowed BOOLEAN NOT NULL CHECK (app_allowed IN (0,1)),
    event_enabled BOOLEAN NOT NULL CHECK (event_enabled IN (0,1))
) ENGINE=InnoDB;
INSERT INTO notification_event_preferences VALUES ('file_saved',1,1), ('auth_granted',1,1);
