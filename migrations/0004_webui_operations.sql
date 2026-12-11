ALTER TABLE deliveries ADD COLUMN created_at INTEGER;
ALTER TABLE deliveries ADD COLUMN failure TEXT;
ALTER TABLE authdock_grants ADD COLUMN granted_at INTEGER;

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
