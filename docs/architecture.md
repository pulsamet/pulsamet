# Architecture de Pulsamet Community

Ce document décrit les choix techniques du MVP et les contrats entre les composants.

## Vue d'ensemble

```mermaid
flowchart TD
    A[Site web / pulsamet.js] -->|POST /api/v1/p| B[Application Laravel Rust]
    B -->|normalisation + écriture durable| C[(PostgreSQL : event_buffer)]
    D[Serveur web : transfert chaque seconde] --> C
    D -->|sessionisation + insertion par lots| E[(ClickHouse : events)]
    F[Dashboard Vue / Inertia] --> B
    B -->|requêtes analytiques| E
    B -->|comptes, sites| G[(PostgreSQL)]
```

## Dépôt

| Chemin | Rôle |
|---|---|
| `src/`, `database/`, `resources/`, `tests/` | Application Laravel Rust (cible `pulsamet-community`), conventions du squelette officiel conservées |
| `crates/collector` | Bibliothèque sans dépendance au framework : validation et normalisation des événements, user-agent, référent, UTM, propriétés, exclusions de chemins, clé visiteur |
| `crates/analytics` | Bibliothèque sans dépendance au framework : client ClickHouse, migrations ClickHouse, insertion par lots, requêtes et définitions des indicateurs |
| `crates/monitoring` | Sondes HTTP, TCP, ICMP et DNS, politique réseau anti-SSRF, RDAP, statistiques et estimation d'impact, stockage ClickHouse des contrôles |
| `crates/kuma` | Lecture en lecture seule des sauvegardes Uptime Kuma (JSON et SQLite), sans secret dans les rapports |
| `tracker/` | Script de tracking TypeScript, compilé vers `public/pulsamet.js` |
| `docker/`, `compose.yaml` | Images et déploiement Community |
| `docs/` | Documentation technique (la documentation d'utilisation est dans pulsamet/docs) |

L'application reste à la racine du workspace plutôt que dans `crates/community` : le squelette officiel compile les migrations et les assets depuis la racine du paquet (`build.rs`, `laravel::db::migrations!`, Vite). Les crates partagées ne dépendent pas de Laravel Rust, ce qui permettra au dépôt Cloud de les réutiliser sans contrainte.

## Collecte

1. `pulsamet.js` envoie un JSON en `text/plain` (pas de requête CORS préalable) via `fetch` avec `keepalive`. Pas de `sendBeacon` : les bloqueurs (EasyPrivacy) rejettent tout beacon envoyé à un autre domaine.
2. `POST /api/v1/p` (ou `/api/v1/collect`, l'ancienne adresse toujours acceptée) lit le corps brut (8 Kio maximum), applique une limite de débit par IP, résout le site par son identifiant public, vérifie que le domaine de la page est autorisé, met de côté les robots (table `bot_hits`, onglet Bots) et ignore les chemins exclus.
3. L'IP et le user-agent servent uniquement à calculer la clé visiteur (voir Confidentialité). L'IP brute n'est jamais stockée.
4. L'événement normalisé est inséré dans `event_buffer` (PostgreSQL) avec une contrainte d'unicité `(site_id, event_id)`. Un renvoi du même événement est ignoré. La réponse `202` n'est envoyée qu'après l'écriture.
5. Chaque seconde, le serveur web transfère le tampon (tâche `events-flush`, protégée par un verrou PostgreSQL pour ne jamais tourner deux fois en même temps). Elle lit le tampon par ordre d'arrivée, attribue les visites, insère le lot dans ClickHouse puis marque les lignes comme transférées. En cas d'échec de ClickHouse, les lignes restent dans le tampon et sont retentées.
6. Les lignes transférées sont conservées 24 heures pour la déduplication, puis purgées.

La file native de Laravel Rust (driver `database`) sert aux travaux ponctuels, comme la suppression des données d'un site. Elle n'est pas utilisée pour chaque événement, car ClickHouse exige des insertions par lots.

## Déduplication

- À la collecte : contrainte unique `(site_id, event_id)` sur `event_buffer` pendant 24 heures.
- Au stockage : `ReplacingMergeTree` dont la clé de tri contient `event_id`. Un lot réinséré après une panne produit des lignes identiques.
- À la lecture : toutes les requêtes utilisent `FINAL`. Aucune garantie exactly-once native de ClickHouse n'est supposée.

## Visites

Une visite est attribuée à l'ingestion. La table `visitor_states` (PostgreSQL) garde, par site et clé visiteur, la visite en cours et l'heure du dernier événement. Un événement survenant plus de 30 minutes après le précédent, ou avec une nouvelle clé visiteur, ouvre une nouvelle visite. L'identifiant de visite est l'`event_id` du premier événement, ce qui rend l'attribution déterministe lors d'une reprise.

La source de la visite (domaine référent et paramètres UTM du premier événement) est recopiée sur chaque événement de la visite, ce qui permet de filtrer toutes les métriques par source.

## Schéma ClickHouse

```sql
CREATE TABLE events (
    site_id UInt64,
    event_id UUID,
    visit_id UUID,
    visitor_key UInt64,
    occurred_at DateTime64(3, 'UTC'),
    received_at DateTime64(3, 'UTC'),
    type LowCardinality(String),          -- 'pageview' ou 'custom'
    name LowCardinality(String),          -- 'pageview' ou nom de l'événement personnalisé
    hostname LowCardinality(String),
    path String,
    referrer_domain LowCardinality(String),  -- '' pour un accès direct
    utm_source LowCardinality(String),
    utm_medium LowCardinality(String),
    utm_campaign LowCardinality(String),
    utm_term String,
    utm_content String,
    device LowCardinality(String),        -- 'desktop', 'mobile', 'tablet'
    browser LowCardinality(String),
    browser_version LowCardinality(String),
    os LowCardinality(String),
    country LowCardinality(String),       -- code ISO 3166-1 alpha-2 ou ''
    language LowCardinality(String),
    props Map(String, String)
)
ENGINE = ReplacingMergeTree(received_at)
PARTITION BY toYYYYMM(occurred_at)
ORDER BY (site_id, toDate(occurred_at), event_id)
```

`occurred_at` est l'heure de réception par l'API de collecte (l'horloge du navigateur n'est pas fiable). `received_at` est l'heure d'insertion dans ClickHouse.

## Indicateurs

| Indicateur | Calcul |
|---|---|
| Pages vues | `countIf(type = 'pageview')` |
| Visiteurs uniques | Sur un jour : `uniqExact(visitor_key)`. Sur plusieurs jours : somme des visiteurs uniques journaliers, affichée sous ce libellé |
| Visites | `uniqExact(visit_id)` |
| Rebond | Visite avec une seule page vue et aucun événement d'engagement configuré pour le site |
| Durée moyenne estimée | Moyenne de `max(occurred_at) - min(occurred_at)` par visite ; une visite à événement unique compte pour 0 |
| Visiteurs actifs | `uniqExact(visitor_key)` sur les cinq dernières minutes |

Les périodes et regroupements par jour ou par heure utilisent le fuseau horaire du site.

## Confidentialité

- Clé visiteur : `SHA-256(sel_du_jour || site_id || ip || user_agent)`, tronquée à 64 bits. Le sel est aléatoire, généré pour chaque jour (dans le fuseau UTC), conservé dans `visitor_salts` et supprimé après 48 heures. Il devient alors impossible de recalculer une clé à partir d'une IP.
- Aucun cookie, aucun stockage local côté navigateur pour l'identification.
- Les paramètres d'URL autres que `utm_*` et le fragment sont supprimés avant stockage.
- Les propriétés d'événements personnalisés sont limitées en nombre et en taille ; les valeurs ressemblant à une adresse e-mail sont rejetées.
- Pays : uniquement si une base GeoIP locale (format MaxMind) est configurée.

## Rétention

`PULSAMET_RETENTION_DAYS` (90 par défaut, 0 pour désactiver) fixe la durée de conservation des événements. Une tâche quotidienne supprime les événements plus anciens. La suppression d'un site supprime ses événements via un job en file.

## Monitoring

Le module surveille la disponibilité de cibles HTTP(S), TCP, ICMP et DNS, indépendamment de la collecte Analytics.

- **Sondes** (`crates/monitoring`) : un adaptateur par protocole, sans état. Chaque résultat porte une catégorie d'erreur normalisée et un diagnostic borné à 200 caractères, sans corps ni en-têtes de réponse. La politique réseau refuse toute adresse non publique (loopback, privée, link-local, CGNAT, métadonnées cloud…) sauf allowlist explicite, et chaque connexion est épinglée à l'adresse validée. Les redirections sont revalidées une à une ; une redirection vers une autre origine perd l'authentification et les en-têtes personnalisés.
- **Planification durable** (`src/monitoring/scheduler.rs`) : chaque échéance devient une ligne `monitor_jobs` unique par moniteur, type et instant. Le worker réserve les travaux avec un bail expirable (`FOR UPDATE SKIP LOCKED`) ; après un arrêt, les baux expirés sont repris et les échéances manquées ne sont pas rejouées en rafale. Une seule séquence active par moniteur : une tentative de confirmation en attente bloque l'échéance suivante.
- **États et incidents** (`state.rs`) : UNKNOWN, UP, SUSPECT, DOWN, PAUSED. Un incident s'ouvre après `1 + retries` échecs consécutifs et se clôt au premier succès. Les tests manuels n'ont aucun effet sur l'état ni sur les statistiques.
- **Alertes** : une outbox PostgreSQL (`monitor_notification_outbox`) avec clé d'idempotence par événement et canal, envoi asynchrone avec backoff exponentiel et six tentatives au plus. Pendant une maintenance, l'alerte de panne attend la fin de la fenêtre et n'est envoyée qu'une fois si la panne persiste.
- **Historique** : les résultats sont recopiés par lots vers `monitor_checks` (ClickHouse, `ReplacingMergeTree` dédupliqué par identifiant de contrôle). Seuls les contrôles périodiques entrent dans la disponibilité ; un moniteur sans contrôle valide affiche « données insuffisantes ».
- **Expirations** : certificat TLS relevé à chaque contrôle HTTPS ; domaine enregistré interrogé par RDAP au plus une fois par jour, avec backoff en cas de limitation. Une date absente reste inconnue.
- **Corrélation** : l'estimation des visites perdues compare chaque tranche de 15 minutes de l'incident aux mêmes heures locales des quatre semaines précédentes (médiane, hors incidents et maintenances, au moins trois comparables). Les incidents simultanés d'un même site sont fusionnés.

Les sondes ICMP utilisent des sockets ping non privilégiées : `compose.yaml` ouvre `net.ipv4.ping_group_range` au conteneur. Sans ce réglage ni `NET_RAW`, les contrôles ICMP sont classés « sonde indisponible » plutôt qu'en panne.
