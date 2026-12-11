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
    public_enabled BOOLEAN NOT NULL DEFAULT FALSE
) ENGINE=InnoDB;
INSERT INTO file_settings (id) VALUES (1);

CREATE TABLE notification_channels (
    name VARCHAR(8) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY CHECK (name IN ('bark','webhook','smtp')),
    enabled BOOLEAN NOT NULL,
    file_saved BOOLEAN NOT NULL,
    config MEDIUMTEXT CHARACTER SET ascii NOT NULL
) ENGINE=InnoDB;

CREATE TABLE deliveries (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    channel VARCHAR(8) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    operation CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    test BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(12) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'pending',
    attempts BIGINT NOT NULL DEFAULT 0,
    next_at BIGINT NOT NULL DEFAULT (UNIX_TIMESTAMP()),
    UNIQUE KEY deliveries_once (channel, operation)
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
