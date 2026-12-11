-- MySQL 8.0 初始化迁移。由发布前的 0001–0008 迁移合并，仅用于新数据库。

-- 实例、账户与会话
CREATE TABLE instance (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    storage_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin UNIQUE
) ENGINE=InnoDB;
INSERT INTO instance (id) VALUES (1);

CREATE TABLE users (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    name VARCHAR(80) NOT NULL UNIQUE,
    role VARCHAR(8) NOT NULL CHECK (role IN ('admin','member')),
    password TEXT,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    totp TEXT,
    last_totp_step BIGINT NOT NULL DEFAULT -1
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE enrollment (
    digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    user_id BIGINT,
    expires BIGINT NOT NULL,
    initial_slot INT GENERATED ALWAYS AS (CASE WHEN user_id IS NULL THEN 1 ELSE NULL END) VIRTUAL,
    UNIQUE KEY one_initial_enrollment (initial_slot),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;

CREATE TABLE sessions (
    digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    expires BIGINT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;

CREATE TABLE recovery_codes (
    digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;

CREATE TABLE passkeys (
    credential VARCHAR(2048) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    data MEDIUMTEXT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE login_attempts (
    user_id BIGINT NOT NULL PRIMARY KEY,
    attempts BIGINT NOT NULL,
    expires BIGINT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;

-- FileDock 文件库
CREATE TABLE files (
    id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    parent CHAR(64) CHARACTER SET ascii COLLATE ascii_bin,
    name VARCHAR(255) NOT NULL,
    directory BOOLEAN NOT NULL CHECK (directory IN (0,1)),
    bytes BIGINT NOT NULL DEFAULT 0 CHECK (bytes >= 0),
    published BOOLEAN NOT NULL DEFAULT FALSE,
    parent_key VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin GENERATED ALWAYS AS (COALESCE(parent,'')) STORED,
    UNIQUE KEY files_sibling_name (parent_key, name),
    FOREIGN KEY (parent) REFERENCES files(id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE file_settings (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    public_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    quota_mib BIGINT NOT NULL DEFAULT 512 CHECK (quota_mib BETWEEN 1 AND 1048576)
) ENGINE=InnoDB;
INSERT INTO file_settings (id) VALUES (1);

-- 通知通道、投递队列与偏好
CREATE TABLE notification_channels (
    name VARCHAR(8) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY CHECK (name IN (_ascii'bark', _ascii'webhook', _ascii'smtp')),
    enabled BOOLEAN NOT NULL,
    file_saved BOOLEAN NOT NULL,
    config MEDIUMTEXT CHARACTER SET ascii NOT NULL,
    auth_granted BOOLEAN NOT NULL DEFAULT FALSE
) ENGINE=InnoDB;

CREATE TABLE deliveries (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    channel VARCHAR(8) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    operation CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    test BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(12) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'pending',
    attempts BIGINT NOT NULL DEFAULT 0,
    next_at BIGINT NOT NULL DEFAULT (UNIX_TIMESTAMP()),
    event VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'file_saved',
    created_at BIGINT,
    failure VARCHAR(16) CHARACTER SET ascii,
    UNIQUE KEY deliveries_once (channel, operation)
) ENGINE=InnoDB;

CREATE TABLE notification_preferences (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    enabled BOOLEAN NOT NULL CHECK (enabled IN (0,1))
) ENGINE=InnoDB;
INSERT INTO notification_preferences (id, enabled) VALUES (1,1);

CREATE TABLE notification_event_preferences (
    event VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    CHECK (event IN ('file_saved','auth_granted')),
    app_allowed BOOLEAN NOT NULL CHECK (app_allowed IN (0,1)),
    event_enabled BOOLEAN NOT NULL CHECK (event_enabled IN (0,1))
) ENGINE=InnoDB;
INSERT INTO notification_event_preferences (event, app_allowed, event_enabled) VALUES ('file_saved',1,1), ('auth_granted',1,1);

-- AuthDock 签名、客户端与授权
CREATE TABLE authdock_signing (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    issuer TEXT NOT NULL,
    private_key TEXT CHARACTER SET ascii NOT NULL,
    subject_key TEXT CHARACTER SET ascii NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE authdock_clients (
    id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    name VARCHAR(160) NOT NULL,
    sector TEXT NOT NULL,
    secret_digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin,
    enabled BOOLEAN NOT NULL DEFAULT TRUE CHECK (enabled IN (0,1))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE authdock_redirects (
    client_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    uri VARCHAR(2048) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    PRIMARY KEY (client_id, uri),
    FOREIGN KEY (client_id) REFERENCES authdock_clients(id) ON DELETE CASCADE
) ENGINE=InnoDB;

CREATE TABLE authdock_grants (
    client_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    user_id BIGINT NOT NULL,
    profile BOOLEAN NOT NULL CHECK (profile IN (0,1)),
    granted_at BIGINT,
    PRIMARY KEY (client_id, user_id),
    FOREIGN KEY (client_id) REFERENCES authdock_clients(id) ON DELETE CASCADE,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;

CREATE TABLE authdock_requests (
    id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    client_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    redirect_uri VARCHAR(2048) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    challenge CHAR(43) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    nonce TEXT,
    state TEXT,
    profile BOOLEAN NOT NULL CHECK (profile IN (0,1)),
    expires BIGINT NOT NULL,
    KEY authdock_requests_expiry (expires),
    FOREIGN KEY (client_id, redirect_uri) REFERENCES authdock_redirects(client_id, uri) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE authdock_codes (
    digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    client_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    user_id BIGINT NOT NULL,
    session_digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    redirect_uri VARCHAR(2048) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    challenge CHAR(43) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    nonce TEXT,
    profile BOOLEAN NOT NULL CHECK (profile IN (0,1)),
    expires BIGINT NOT NULL,
    KEY authdock_codes_expiry (expires),
    FOREIGN KEY (client_id, redirect_uri) REFERENCES authdock_redirects(client_id, uri) ON DELETE CASCADE,
    FOREIGN KEY (client_id, user_id) REFERENCES authdock_grants(client_id, user_id) ON DELETE CASCADE,
    FOREIGN KEY (session_digest) REFERENCES sessions(digest) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE authdock_access (
    digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
    client_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    user_id BIGINT NOT NULL,
    session_digest CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    profile BOOLEAN NOT NULL CHECK (profile IN (0,1)),
    expires BIGINT NOT NULL,
    KEY authdock_access_expiry (expires),
    FOREIGN KEY (client_id, user_id) REFERENCES authdock_grants(client_id, user_id) ON DELETE CASCADE,
    FOREIGN KEY (session_digest) REFERENCES sessions(digest) ON DELETE CASCADE
) ENGINE=InnoDB;

-- 运维审计与日志
CREATE TABLE audit_records (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    at BIGINT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    result VARCHAR(16) NOT NULL CHECK(result IN ('success','failure')),
    detail TEXT NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;

CREATE TABLE system_records (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    at BIGINT NOT NULL,
    level VARCHAR(16) NOT NULL CHECK(level IN ('info','warning','error')),
    component VARCHAR(32) NOT NULL,
    summary TEXT NOT NULL,
    detail TEXT NOT NULL,
    delivery_id BIGINT
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_bin;
CREATE INDEX system_records_time_idx ON system_records (at, id);

-- 软件升级
CREATE TABLE upgrade_settings (
    id BIGINT PRIMARY KEY CHECK (id = 1),
    provider VARCHAR(8) NOT NULL,
    owner VARCHAR(100) NOT NULL,
    repository VARCHAR(100) NOT NULL,
    credential TEXT,
    check_hours BIGINT NOT NULL CHECK (check_hours BETWEEN 1 AND 168),
    auto_check BOOLEAN NOT NULL,
    auto_install BOOLEAN NOT NULL,
    checked_at BIGINT,
    check_status VARCHAR(32),
    latest_version VARCHAR(64),
    gitea_base TEXT
) ENGINE=InnoDB;
INSERT INTO upgrade_settings (id, provider, owner, repository, check_hours, auto_check, auto_install)
VALUES (1, 'github', 'ConRaD-1009', 'nexora', 24, 0, 0);
