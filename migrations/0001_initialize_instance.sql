CREATE TABLE instance (
    id INTEGER PRIMARY KEY CHECK (id = 1)
) STRICT;

INSERT INTO instance (id) VALUES (1);
