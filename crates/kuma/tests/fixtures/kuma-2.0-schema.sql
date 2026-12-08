-- RECONSTITUTION : schéma des tables utiles d'Uptime Kuma 2.0 (migrations knex), écrit de mémoire,
-- pas extrait d'une vraie base. Par rapport à 1.23 : colonnes `conditions` et `json_path_operator`
-- sur `monitor`, `password` sur `status_page`. Données fictives et anonymisées.

CREATE TABLE monitor (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    name VARCHAR(150),
    active BOOLEAN DEFAULT 1 NOT NULL,
    user_id INTEGER,
    "interval" INTEGER DEFAULT 20 NOT NULL,
    url TEXT,
    type VARCHAR(20),
    weight INTEGER DEFAULT 2000,
    hostname VARCHAR(255),
    port INTEGER,
    created_date DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    keyword VARCHAR(255),
    maxretries INTEGER NOT NULL DEFAULT 0,
    ignore_tls BOOLEAN DEFAULT 0 NOT NULL,
    upside_down BOOLEAN DEFAULT 0 NOT NULL,
    maxredirects INTEGER DEFAULT 10 NOT NULL,
    accepted_statuscodes_json TEXT DEFAULT '["200-299"]' NOT NULL,
    dns_resolve_type VARCHAR(5),
    dns_resolve_server VARCHAR(255),
    retry_interval INTEGER DEFAULT 0 NOT NULL,
    push_token VARCHAR(32) DEFAULT NULL,
    method TEXT DEFAULT 'GET' NOT NULL,
    body TEXT DEFAULT NULL,
    headers TEXT DEFAULT NULL,
    basic_auth_user TEXT DEFAULT NULL,
    basic_auth_pass TEXT DEFAULT NULL,
    proxy_id INTEGER,
    expiry_notification BOOLEAN DEFAULT 0,
    parent INTEGER DEFAULT NULL,
    auth_method TEXT,
    json_path TEXT,
    json_path_operator VARCHAR(10),
    expected_value VARCHAR(255),
    timeout DOUBLE DEFAULT 0 NOT NULL,
    invert_keyword BOOLEAN DEFAULT 0 NOT NULL,
    resend_interval INTEGER DEFAULT 0 NOT NULL,
    http_body_encoding VARCHAR(25) DEFAULT 'json',
    conditions TEXT DEFAULT '[]' NOT NULL
);

CREATE TABLE notification (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    name VARCHAR(255),
    config TEXT,
    active BOOLEAN DEFAULT 1 NOT NULL,
    user_id INTEGER,
    is_default BOOLEAN DEFAULT 0 NOT NULL
);

CREATE TABLE monitor_notification (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    monitor_id INTEGER NOT NULL,
    notification_id INTEGER NOT NULL
);

CREATE TABLE heartbeat (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    important BOOLEAN DEFAULT 0 NOT NULL,
    monitor_id INTEGER NOT NULL,
    status SMALLINT NOT NULL,
    msg TEXT,
    time DATETIME NOT NULL,
    ping INTEGER,
    duration INTEGER DEFAULT 0 NOT NULL,
    down_count INTEGER DEFAULT 0 NOT NULL,
    retries INTEGER DEFAULT 0
);

CREATE TABLE maintenance (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    title VARCHAR(150) NOT NULL,
    description TEXT NOT NULL,
    user_id INTEGER,
    active BOOLEAN DEFAULT 1 NOT NULL,
    strategy VARCHAR(50) DEFAULT 'single' NOT NULL,
    start_date DATETIME,
    end_date DATETIME,
    start_time TIME,
    end_time TIME,
    weekdays VARCHAR(250) DEFAULT '[]',
    days_of_month TEXT DEFAULT '[]',
    interval_day INTEGER,
    cron TEXT,
    duration INTEGER,
    timezone VARCHAR(255)
);

CREATE TABLE monitor_maintenance (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    monitor_id INTEGER NOT NULL,
    maintenance_id INTEGER NOT NULL
);

CREATE TABLE status_page (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    slug VARCHAR(255) NOT NULL UNIQUE,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    icon VARCHAR(255) NOT NULL,
    theme VARCHAR(30) NOT NULL,
    published BOOLEAN DEFAULT 1 NOT NULL,
    search_engine_index BOOLEAN DEFAULT 1 NOT NULL,
    show_tags BOOLEAN DEFAULT 0 NOT NULL,
    password VARCHAR(255),
    footer_text TEXT,
    custom_css TEXT
);

CREATE TABLE "group" (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    name VARCHAR(255) NOT NULL,
    created_date DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    public BOOLEAN DEFAULT 0 NOT NULL,
    active BOOLEAN DEFAULT 1 NOT NULL,
    weight INTEGER NOT NULL DEFAULT 1000,
    status_page_id INTEGER
);

CREATE TABLE monitor_group (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    monitor_id INTEGER NOT NULL,
    group_id INTEGER NOT NULL,
    weight INTEGER NOT NULL DEFAULT 1000,
    send_url BOOLEAN DEFAULT 0 NOT NULL
);

CREATE TABLE setting (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    "key" VARCHAR(200) NOT NULL UNIQUE,
    value TEXT,
    type VARCHAR(20)
);

INSERT INTO setting ("key", value, type) VALUES ('serverTimezone', '"UTC"', 'general');

INSERT INTO notification (id, name, config, active) VALUES
    (1, 'Telegram', '{"name":"Telegram","type":"telegram","telegramBotToken":"987:telegram-token-secret","telegramChatID":"42"}', 1);

INSERT INTO monitor (id, name, "interval", type, url, method, hostname, port, dns_resolve_type, dns_resolve_server,
                     json_path, json_path_operator, expected_value, timeout, parent, conditions, maxredirects, expiry_notification)
VALUES
    (1, 'Equipe A', 60, 'group', NULL, 'GET', NULL, NULL, NULL, NULL, NULL, NULL, NULL, 0, NULL, '[]', 10, 0),
    (2, 'Latence API', 60, 'json-query', 'https://api.example.test/metrics', 'GET', NULL, NULL, NULL, NULL, '$.data.latency', '<=', '250', 48, 1, '[]', 10, 0),
    (3, 'Resolution AAAA', 120, 'dns', NULL, 'GET', 'example.test', 5353, 'AAAA', '2001:4860:4860::8888', NULL, NULL, NULL, 48, 1, '[{"type":"expression","andOr":"and","variable":"record","operator":"contains","value":"x"}]', 10, 0),
    (4, 'Enregistrement SRV', 120, 'dns', NULL, 'GET', 'example.test', 53, 'SRV', '1.1.1.1', NULL, NULL, NULL, 48, 1, '[]', 10, 0),
    (5, 'Mongo', 60, 'mongodb', NULL, 'GET', NULL, NULL, NULL, NULL, NULL, NULL, NULL, 48, NULL, '[]', 10, 0);

INSERT INTO monitor_notification (monitor_id, notification_id) VALUES (2, 1);

INSERT INTO status_page (id, slug, title, description, icon, theme, published, password) VALUES
    (1, 'interne', 'Interne', NULL, '/icon.svg', 'dark', 0, 'status-page-password-secret');
INSERT INTO "group" (id, name, public, weight, status_page_id) VALUES (1, 'Metriques', 1, 1, 1);
INSERT INTO monitor_group (monitor_id, group_id, weight) VALUES (2, 1, 1);

INSERT INTO heartbeat (important, monitor_id, status, msg, time, ping) VALUES
    (0, 2, 1, 'ok', '2026-02-01 08:00:00.000', 40),
    (0, 2, 1, 'ok', '2026-02-01 08:01:00.000', 41),
    (0, 2, 0, 'secret-in-msg', '2026-02-01 08:02:00.000', NULL),
    (1, 2, 1, 'ok', '2026-02-01 08:03:00.000', 39),
    (0, 2, 1, 'ok', '2026-02-01 08:04:00.000', 38);
