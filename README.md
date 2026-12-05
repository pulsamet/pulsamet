<p align="center"><img src="docs/assets/logo.webp" alt="Pulsamet" width="220"></p>

# Pulsamet

Pulsamet est un outil d'analytique web auto-hébergé et respectueux de la vie privée. Il mesure les pages vues, les visiteurs, les sources de trafic et les événements personnalisés de vos sites, sans cookie et sans stocker d'adresse IP.

- Script de tracking léger, sans cookie (`/pulsamet.js`).
- Tableau de bord : pages, sources, audience, événements, temps réel, parcours des sessions (sur une même journée).
- Clé visiteur anonyme à rotation quotidienne, pas de suivi inter-jours.
- Un binaire unique (Laravel for Rust, interface Vue 3 + Inertia), PostgreSQL pour les données transactionnelles et ClickHouse pour les événements.
- Déploiement par Docker Compose.

Le framework utilisé, Laravel for Rust 0.2, est en beta. Aucune mesure de performance n'a encore été faite (voir [docs/benchmarks.md](docs/benchmarks.md)).

## Démarrage rapide

```bash
cp .env.production.example .env
# renseignez APP_URL, APP_KEY, POSTGRES_PASSWORD et CLICKHOUSE_PASSWORD
docker compose up -d
```

Ouvrez l'instance derrière un reverse proxy HTTPS : l'interface vous invite à créer le premier administrateur sur `/setup`. Créez ensuite un site et collez le snippet affiché dans le `<head>` de vos pages :

```html
<script defer src="https://analytics.example.com/pulsamet.js" data-site="IDENTIFIANT_PUBLIC"></script>
```

Le détail, y compris la génération de `APP_KEY`, est dans la [documentation d'installation](https://github.com/pulsamet/docs/blob/main/installation.md).

## Documentation

La documentation d'utilisation est dans le dépôt [pulsamet/docs](https://github.com/pulsamet/docs) :

- [Installation](https://github.com/pulsamet/docs/blob/main/installation.md)
- [Exploitation : sauvegardes, mises à jour, récupération d'accès](https://github.com/pulsamet/docs/blob/main/operations.md)
- [Suivi des visites : script, événements, consentement](https://github.com/pulsamet/docs/blob/main/tracking.md)
- [API serveur : envoyer des événements depuis votre backend](https://github.com/pulsamet/docs/blob/main/server-api.md)
- [Confidentialité](https://github.com/pulsamet/docs/blob/main/privacy.md)

La documentation technique reste ici :

- [Architecture](docs/architecture.md)
- [Développement](docs/development.md)
- [Benchmarks](docs/benchmarks.md)

## Licence

Licence : à confirmer. Le fichier `Cargo.toml` déclare `AGPL-3.0-only`, alors que `LICENSE.md` contient la licence MIT du squelette Laravel for Rust (Laravel Holdings Inc.).
