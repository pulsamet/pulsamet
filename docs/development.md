# Développement

## Prérequis

- Rust (avec `~/.cargo/bin` dans le `PATH`), Node.js `^22.18.0`, `^24.11.0` ou `>=26.0.0`, Docker.
- Le framework est Laravel for Rust 0.2 (beta). Les conventions du projet sont décrites dans `AGENTS.md`.

## Documentation intégrée

La documentation d'utilisation vient du dépôt [pulsamet/docs](https://github.com/pulsamet/docs), monté en sous-module dans `resources/docs`. `build.rs` la convertit en HTML et l'intègre au binaire : la rubrique Documentation de l'interface montre donc la documentation de la version installée, sans appel extérieur.

- Après un `git clone`, récupérez-la avec `git submodule update --init` (ou clonez avec `--recurse-submodules`). Sans elle, le projet compile mais la rubrique est vide et un avertissement le signale.
- Pour reprendre la dernière version de la branche `0.x` : `git submodule update --remote resources/docs`, puis commitez le nouveau pointeur.

## Services de développement

`docker/compose.dev.yaml` démarre PostgreSQL 18, ClickHouse 25.8 et Mailpit, liés à `127.0.0.1` :

```bash
docker compose -f docker/compose.dev.yaml up -d
```

| Service | Accès |
|---|---|
| PostgreSQL | `127.0.0.1:5432`, utilisateur `postgres`, mot de passe `password`, base `pulsamet` |
| ClickHouse | `127.0.0.1:8123`, utilisateur `pulsamet`, mot de passe `password`, base `pulsamet` |
| Mailpit | SMTP `127.0.0.1:1025`, interface http://127.0.0.1:8025 |

Pour recevoir les e-mails dans Mailpit, utilisez dans `.env` : `MAIL_MAILER=smtp`, `MAIL_HOST=127.0.0.1`, `MAIL_PORT=1025`, `MAIL_ENCRYPTION=none`.

Copiez `.env.example` en `.env` (renseignez `APP_KEY` avec `laravel key:generate` ou `cargo run -- key:generate`, et ajustez `DATABASE_URL` et les variables `CLICKHOUSE_*` vers les services ci-dessus). Puis :

```bash
cargo run -- migrate
cargo run -- clickhouse:migrate
npm install
npm run dev
```

`npm run dev` lance le serveur (qui transfère les événements vers ClickHouse chaque seconde), le worker de file, le planificateur et Vite. Pour vider le tampon à la main : `cargo run -- events:flush`.

## Tests

Les tests ont besoin des deux bases. Créez un fichier `.env.testing` (ignoré par git) à la racine :

```
DATABASE_URL=postgres://postgres:password@127.0.0.1:5432/pulsamet_test
CLICKHOUSE_URL=http://127.0.0.1:8123
CLICKHOUSE_USER=pulsamet
CLICKHOUSE_PASSWORD=password
```

Commandes :

```bash
cargo test --workspace            # tests Rust (application et crates)
cargo test dashboard              # filtrer par nom
npm test                          # tests du tracker (vite-plus)
npm run types:check               # types de l'interface et du tracker
npm run check                     # lint et format du frontend (npm run check:fix pour corriger)
cargo clippy --workspace --all-targets
cargo fmt                         # cargo fmt --check en CI
```

La CI (`.github/workflows/ci.yml`) exécute `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace` contre PostgreSQL et ClickHouse, ainsi qu'un job frontend.

## Build du tracker

```bash
npm run build:tracker
```

La commande compile `tracker/src/main.ts` vers `public/pulsamet.js` (configuration `tracker/vite.config.ts`) puis `tracker/check-size.mjs` vérifie que le fichier pèse 5 Kio compressé en gzip au maximum. `npm run build` construit aussi les assets de l'interface.

## Structure du workspace

| Chemin | Rôle |
|---|---|
| `src/`, `database/`, `resources/`, `tests/` | Application Laravel for Rust : routes, handlers, console, ingestion, interface Vue + Inertia |
| `crates/collector` | Validation et normalisation des événements, détection des robots, domaines et chemins, clé visiteur. Sans dépendance au framework |
| `crates/analytics` | Client ClickHouse, migrations ClickHouse, insertion par lots, requêtes. Sans dépendance au framework |
| `tracker/` | Script de tracking TypeScript |
| `docker/`, `compose.yaml`, `Dockerfile` | Services de développement et déploiement |
| `docs/` | Documentation technique (la documentation d'utilisation est dans pulsamet/docs) |
| `resources/docs` | Sous-module pulsamet/docs : documentation d'utilisation intégrée à l'interface |

Commandes de l'application : `cargo run -- <commande>` (ou `laravel <commande>` si le CLI est installé), par exemple `route:list`, `events:flush`, `events:purge`, `user:create-admin`, `user:reset-password`.

Voir `docs/architecture.md` pour les contrats entre composants.

## Images

Un tag `v*` déclenche `.github/workflows/release.yml`, qui publie l'image multi-architecture (`linux/amd64`, `linux/arm64`) sur `ghcr.io/<propriétaire du dépôt>` avec les tags `x.y.z`, `x.y` et `latest`.
