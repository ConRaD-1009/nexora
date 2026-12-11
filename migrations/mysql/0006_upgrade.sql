CREATE TABLE upgrade_settings (
    id BIGINT PRIMARY KEY CHECK (id = 1),
    provider VARCHAR(8) NOT NULL,
    owner VARCHAR(100) NOT NULL,
    repository VARCHAR(100) NOT NULL,
    credential TEXT,
    check_hours BIGINT NOT NULL CHECK (check_hours BETWEEN 1 AND 168),
    auto_check BOOLEAN NOT NULL,
    auto_install BOOLEAN NOT NULL,
    checked_at BIGINT,
    check_status VARCHAR(32),
    latest_version VARCHAR(64)
) ENGINE=InnoDB;
INSERT INTO upgrade_settings (id, provider, owner, repository, check_hours, auto_check, auto_install)
VALUES (1, 'github', 'ConRaD-1009', 'nexora', 24, 0, 0);
