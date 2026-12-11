ALTER TABLE deliveries ADD COLUMN created_at BIGINT;
ALTER TABLE deliveries ADD COLUMN failure VARCHAR(16) CHARACTER SET ascii;
ALTER TABLE authdock_grants ADD COLUMN granted_at BIGINT;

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
