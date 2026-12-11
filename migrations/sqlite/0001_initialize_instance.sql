-- SQLite 初始化迁移。由发布前的 0001–0008 迁移合并，仅用于新数据库。

-- 实例、账户与会话
CREATE TABLE instance (
    id INTEGER PRIMARY KEY CHECK (id = 1)
) STRICT;
INSERT INTO instance (id) VALUES (1);

CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    role TEXT NOT NULL CHECK(role IN ('admin','member')),
    password TEXT,
    active INTEGER NOT NULL DEFAULT 1,
    totp TEXT,
    last_totp_step INTEGER NOT NULL DEFAULT -1
);

CREATE TABLE enrollment (
    digest TEXT PRIMARY KEY,
    user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
    expires INTEGER NOT NULL
);
CREATE UNIQUE INDEX one_initial_enrollment ON enrollment ((1)) WHERE user_id IS NULL;

CREATE TABLE sessions (
    digest TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires INTEGER NOT NULL
);

CREATE TABLE recovery_codes (
    digest TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE passkeys (
    credential TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    data TEXT NOT NULL
);

CREATE TABLE login_attempts (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    attempts INTEGER NOT NULL,
    expires INTEGER NOT NULL
);

-- FileDock 文件库
CREATE TABLE files (
    id TEXT PRIMARY KEY,
    parent TEXT REFERENCES files(id),
    name TEXT NOT NULL,
    directory INTEGER NOT NULL,
    bytes INTEGER NOT NULL DEFAULT 0,
    published INTEGER NOT NULL DEFAULT 0,
    CHECK(directory IN (0,1)),
    CHECK(bytes >= 0)
);
CREATE UNIQUE INDEX files_sibling_name ON files (coalesce(parent,''), name);

CREATE TABLE file_settings (
    id INTEGER PRIMARY KEY CHECK(id=1),
    public_enabled INTEGER NOT NULL DEFAULT 0,
    quota_mib INTEGER NOT NULL DEFAULT 512 CHECK (quota_mib BETWEEN 1 AND 1048576)
);
INSERT INTO file_settings(id) VALUES (1);

-- 通知通道、投递队列与偏好
CREATE TABLE notification_channels (
    name TEXT PRIMARY KEY CHECK(name IN ('bark','webhook','smtp')),
    enabled INTEGER NOT NULL,
    file_saved INTEGER NOT NULL,
    config TEXT NOT NULL,
    auth_granted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE deliveries (
    id INTEGER PRIMARY KEY,
    channel TEXT NOT NULL,
    operation TEXT NOT NULL,
    test INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    next_at INTEGER NOT NULL DEFAULT (unixepoch()),
    event TEXT NOT NULL DEFAULT 'file_saved',
    created_at INTEGER,
    failure TEXT,
    UNIQUE(channel, operation)
);

CREATE TABLE notification_preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    enabled INTEGER NOT NULL CHECK (enabled IN (0,1))
);
INSERT INTO notification_preferences (id, enabled) VALUES (1,1);

CREATE TABLE notification_event_preferences (
    event TEXT PRIMARY KEY CHECK (event IN ('file_saved','auth_granted')),
    app_allowed INTEGER NOT NULL CHECK (app_allowed IN (0,1)),
    event_enabled INTEGER NOT NULL CHECK (event_enabled IN (0,1))
);
INSERT INTO notification_event_preferences (event, app_allowed, event_enabled) VALUES ('file_saved',1,1), ('auth_granted',1,1);

-- AuthDock 签名、客户端与授权
CREATE TABLE authdock_signing (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    issuer TEXT NOT NULL,
    private_key TEXT NOT NULL,
    subject_key TEXT NOT NULL
);

CREATE TABLE authdock_clients (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    sector TEXT NOT NULL,
    secret_digest TEXT,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1))
);

CREATE TABLE authdock_redirects (
    client_id TEXT NOT NULL REFERENCES authdock_clients(id) ON DELETE CASCADE,
    uri TEXT NOT NULL,
    PRIMARY KEY (client_id, uri)
);

CREATE TABLE authdock_grants (
    client_id TEXT NOT NULL REFERENCES authdock_clients(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    profile INTEGER NOT NULL CHECK (profile IN (0,1)),
    granted_at INTEGER,
    PRIMARY KEY (client_id, user_id)
);

CREATE TABLE authdock_requests (
    id TEXT PRIMARY KEY,
    client_id TEXT NOT NULL,
    redirect_uri TEXT NOT NULL,
    challenge TEXT NOT NULL,
    nonce TEXT,
    state TEXT,
    profile INTEGER NOT NULL CHECK (profile IN (0,1)),
    expires INTEGER NOT NULL,
    FOREIGN KEY (client_id, redirect_uri) REFERENCES authdock_redirects(client_id, uri) ON DELETE CASCADE
);
CREATE INDEX authdock_requests_expiry ON authdock_requests(expires);
CREATE INDEX authdock_requests_client ON authdock_requests(client_id);

CREATE TABLE authdock_codes (
    digest TEXT PRIMARY KEY,
    client_id TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    session_digest TEXT NOT NULL REFERENCES sessions(digest) ON DELETE CASCADE,
    redirect_uri TEXT NOT NULL,
    challenge TEXT NOT NULL,
    nonce TEXT,
    profile INTEGER NOT NULL CHECK (profile IN (0,1)),
    expires INTEGER NOT NULL,
    FOREIGN KEY (client_id, redirect_uri) REFERENCES authdock_redirects(client_id, uri) ON DELETE CASCADE,
    FOREIGN KEY (client_id, user_id) REFERENCES authdock_grants(client_id, user_id) ON DELETE CASCADE
);
CREATE INDEX authdock_codes_expiry ON authdock_codes(expires);
CREATE INDEX authdock_codes_grant ON authdock_codes(client_id, user_id);
CREATE INDEX authdock_codes_session ON authdock_codes(session_digest);

CREATE TABLE authdock_access (
    digest TEXT PRIMARY KEY,
    client_id TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    session_digest TEXT NOT NULL REFERENCES sessions(digest) ON DELETE CASCADE,
    profile INTEGER NOT NULL CHECK (profile IN (0,1)),
    expires INTEGER NOT NULL,
    FOREIGN KEY (client_id, user_id) REFERENCES authdock_grants(client_id, user_id) ON DELETE CASCADE
);
CREATE INDEX authdock_access_expiry ON authdock_access(expires);
CREATE INDEX authdock_access_grant ON authdock_access(client_id, user_id);
CREATE INDEX authdock_access_session ON authdock_access(session_digest);

-- 运维审计与日志
CREATE TABLE audit_records (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    result TEXT NOT NULL CHECK(result IN ('success','failure')),
    detail TEXT NOT NULL
);

CREATE TABLE system_records (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    level TEXT NOT NULL CHECK(level IN ('info','warning','error')),
    component TEXT NOT NULL,
    summary TEXT NOT NULL,
    detail TEXT NOT NULL,
    delivery_id INTEGER
);
CREATE INDEX system_records_time_idx ON system_records (at, id);

-- 软件升级
CREATE TABLE upgrade_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    provider TEXT NOT NULL,
    owner TEXT NOT NULL,
    repository TEXT NOT NULL,
    credential TEXT,
    check_hours INTEGER NOT NULL CHECK (check_hours BETWEEN 1 AND 168),
    auto_check INTEGER NOT NULL,
    auto_install INTEGER NOT NULL,
    checked_at INTEGER,
    check_status TEXT,
    latest_version TEXT,
    gitea_base TEXT
);
INSERT INTO upgrade_settings (id, provider, owner, repository, check_hours, auto_check, auto_install)
VALUES (1, 'github', 'ConRaD-1009', 'nexora', 24, 0, 0);
