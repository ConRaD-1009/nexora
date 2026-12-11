CREATE TABLE instance (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    storage_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin UNIQUE
) ENGINE=InnoDB;
INSERT INTO instance (id) VALUES (1);
