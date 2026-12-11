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

ALTER TABLE notification_channels ADD COLUMN auth_granted BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE deliveries ADD COLUMN event VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'file_saved';
