-- RECONSTITUTION : schéma des tables utiles d'Uptime Kuma 1.23 (db/kuma.sql + migrations knex),
-- écrit de mémoire, pas extrait d'une vraie base. Les données sont fictives et anonymisées.
-- Les colonnes sans intérêt pour l'import (MQTT, base de données, etc.) sont volontairement omises.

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
    dns_last_result VARCHAR(255),
    retry_interval INTEGER DEFAULT 0 NOT NULL,
    push_token VARCHAR(20) DEFAULT NULL,
    method TEXT DEFAULT 'GET' NOT NULL,
    body TEXT DEFAULT NULL,
    headers TEXT DEFAULT NULL,
    basic_auth_user TEXT DEFAULT NULL,
    basic_auth_pass TEXT DEFAULT NULL,
    docker_host INTEGER,
    docker_container VARCHAR(255),
    proxy_id INTEGER,
    expiry_notification BOOLEAN DEFAULT 1,
    parent INTEGER DEFAULT NULL,
    auth_method TEXT,
    json_path TEXT,
    expected_value VARCHAR(255),
    timeout DOUBLE DEFAULT 0 NOT NULL,
    invert_keyword BOOLEAN DEFAULT 0 NOT NULL,
    resend_interval INTEGER DEFAULT 0 NOT NULL,
    http_body_encoding VARCHAR(25) DEFAULT 'json'
);

CREATE TABLE notification (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    name VARCHAR(255),
    config VARCHAR(255),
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
    duration INTEGER DEFAULT 0 NOT NULL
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

INSERT INTO setting ("key", value, type) VALUES
    ('version', '1.23.16', NULL),
    ('serverTimezone', '"Europe/Paris"', 'general'),
    ('primaryBaseURL', '"https://status.example.test"', 'general');

INSERT INTO notification (id, name, config, active, is_default) VALUES
    (1, 'Discord equipe', '{"name":"Discord equipe","type":"discord","discordWebhookUrl":"https://discord.com/api/webhooks/111/discord-token-secret"}', 1, 1),
    (2, 'Mail admins', '{"name":"Mail admins","type":"smtp","smtpHost":"smtp.example.test","smtpPassword":"smtp-password-secret","smtpTo":"ops@example.test"}', 1, 0),
    (3, 'Pushover', '{"name":"Pushover","type":"pushover","pushoverAppToken":"pushover-app-secret"}', 1, 0);

INSERT INTO monitor (id, name, active, "interval", type, url, method, hostname, port, keyword, maxretries,
                     ignore_tls, upside_down, maxredirects, accepted_statuscodes_json, dns_resolve_type,
                     dns_resolve_server, retry_interval, headers, body, basic_auth_user, basic_auth_pass,
                     auth_method, parent, json_path, expected_value, timeout, invert_keyword, push_token,
                     docker_container, http_body_encoding)
VALUES
    (1, 'Production', 1, 60, 'group', NULL, 'GET', NULL, NULL, NULL, 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 0, 0, NULL, NULL, 'json'),
    (2, 'API publique', 1, 30, 'http', 'https://api.example.test/health', 'GET', NULL, NULL, NULL, 2, 1, 0, 5, '["200-299","301"]', NULL, NULL, 15, '{"X-Api-Key": "api-key-secret"}', NULL, 'monitor', 'hunter2-secret', 'basic', 1, NULL, NULL, 24, 0, NULL, NULL, 'json'),
    (3, 'Page d''accueil', 1, 60, 'keyword', 'https://www.example.test/', 'GET', NULL, NULL, 'Maintenance en cours', 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, 1, NULL, NULL, 48, 1, NULL, NULL, 'json'),
    (4, 'Statut JSON', 1, 120, 'json-query', 'https://api.example.test/status', 'GET', NULL, NULL, NULL, 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, 1, 'data.services[0].status', 'ok', 48, 0, NULL, NULL, 'json'),
    (5, 'Base de donnees', 1, 60, 'port', NULL, 'GET', 'db.example.test', 5432, NULL, 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 48, 0, NULL, NULL, 'json'),
    (6, 'Passerelle', 0, 20, 'ping', NULL, 'GET', 'gw.example.test', NULL, NULL, 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 16, 0, NULL, NULL, 'json'),
    (7, 'MX example', 1, 300, 'dns', NULL, 'GET', 'example.test', 53, NULL, 0, 0, 0, 10, '["200-299"]', 'MX', '9.9.9.9', 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 48, 0, NULL, NULL, 'json'),
    (8, 'Conteneur web', 1, 60, 'docker', NULL, 'GET', NULL, NULL, NULL, 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 48, 0, NULL, 'web', 'json'),
    (9, 'Cron sauvegarde', 1, 86400, 'push', NULL, 'GET', NULL, NULL, NULL, 0, 0, 0, 10, '["200-299"]', NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 0, 0, 'push-token-secret', NULL, 'json');

INSERT INTO monitor_notification (monitor_id, notification_id) VALUES (2, 1), (2, 2), (3, 1);

INSERT INTO maintenance (id, title, description, active, strategy, start_date, end_date, start_time, end_time, weekdays, cron, duration, timezone) VALUES
    (1, 'Migration base', 'Coupure planifiee', 1, 'single', '2026-01-10 22:00:00', '2026-01-11 02:00:00', NULL, NULL, '[]', NULL, NULL, 'Europe/Paris'),
    (2, 'Fenetre hebdo', '', 1, 'recurring-weekday', NULL, NULL, '03:00', '04:30', '[0,2,6]', NULL, NULL, 'SAME_AS_SERVER'),
    (3, 'Tache cron', '', 1, 'cron', NULL, NULL, NULL, NULL, '[]', '0 3 * * *', 60, 'UTC');

INSERT INTO monitor_maintenance (monitor_id, maintenance_id) VALUES (2, 1), (5, 1), (3, 2);

INSERT INTO status_page (id, slug, title, description, icon, theme, published) VALUES
    (1, 'status', 'Etat des services', 'Page publique', '/icon.svg', 'auto', 1);
INSERT INTO "group" (id, name, public, weight, status_page_id) VALUES
    (1, 'Services', 1, 2, 1),
    (2, 'Infrastructure', 1, 1, 1),
    (3, 'Orphelin', 0, 5, NULL);
INSERT INTO monitor_group (monitor_id, group_id, weight) VALUES (3, 1, 2), (2, 1, 1), (5, 2, 1);

INSERT INTO heartbeat (important, monitor_id, status, msg, time, ping) VALUES
    (1, 2, 1, '200 - OK', '2026-01-01 10:00:00.000', 120),
    (0, 2, 1, '200 - OK', '2026-01-01 10:00:30.000', 118),
    (1, 2, 0, 'connect ECONNREFUSED token=heartbeat-msg-secret', '2026-01-01 10:01:00.000', NULL),
    (0, 2, 2, 'retry', '2026-01-01 10:01:30.000', NULL),
    (1, 2, 1, '200 - OK', '2026-01-01 10:02:00.000', 95),
    (0, 5, 3, 'maintenance', '2026-01-01 10:02:00.000', NULL),
    (0, 5, 9, 'statut invalide', '2026-01-01 10:03:00.000', NULL);
