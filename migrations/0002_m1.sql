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
CREATE TABLE file_settings (id INTEGER PRIMARY KEY CHECK(id=1), public_enabled INTEGER NOT NULL DEFAULT 0);
INSERT INTO file_settings(id) VALUES (1);
CREATE TABLE notification_channels (
 name TEXT PRIMARY KEY CHECK(name IN ('bark','webhook','smtp')),
 enabled INTEGER NOT NULL,
 file_saved INTEGER NOT NULL,
 config TEXT NOT NULL
);
CREATE TABLE deliveries (
 id INTEGER PRIMARY KEY,
 channel TEXT NOT NULL,
 operation TEXT NOT NULL,
 test INTEGER NOT NULL DEFAULT 0,
 status TEXT NOT NULL DEFAULT 'pending',
 attempts INTEGER NOT NULL DEFAULT 0,
 next_at INTEGER NOT NULL DEFAULT (unixepoch()),
 UNIQUE(channel, operation)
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
