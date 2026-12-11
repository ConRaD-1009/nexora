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

ALTER TABLE notification_channels ADD COLUMN auth_granted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE deliveries ADD COLUMN event TEXT NOT NULL DEFAULT 'file_saved';
