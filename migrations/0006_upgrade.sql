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
    latest_version TEXT
);
INSERT INTO upgrade_settings (id, provider, owner, repository, check_hours, auto_check, auto_install)
VALUES (1, 'github', 'ConRaD-1009', 'nexora', 24, 0, 0);
