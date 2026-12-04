# Installation

Pulsamet se déploie avec Docker Compose, en trois conteneurs : l'application (`app`, qui réunit le serveur web, le worker et le planificateur), PostgreSQL et ClickHouse.

## Prérequis

- Une machine Linux avec Docker et le plugin Docker Compose.
- Un nom de domaine pointant vers la machine (par exemple `analytics.example.com`).
- Un reverse proxy qui termine le HTTPS (Caddy ou nginx, voir plus bas).
- Facultatif : un serveur SMTP.

Pulsamet repose sur Laravel for Rust 0.2, encore en beta : lisez la section « Limites connues » de `docs/operations.md` avant de l'utiliser en production.

## 1. Récupérer les fichiers

Placez `compose.yaml` et `.env.production.example` du dépôt dans un répertoire dédié, puis copiez le fichier d'exemple :

```bash
cp .env.production.example .env
```

## 2. Renseigner `.env`

Les variables obligatoires, sans valeur par défaut dans `compose.yaml`, sont `APP_URL`, `APP_KEY`, `POSTGRES_PASSWORD` et `CLICKHOUSE_PASSWORD`.

Générez la clé de l'application :

```bash
docker run --rm ghcr.io/pulsamet/pulsamet pulsamet key:generate --show
```

Copiez la valeur affichée dans `APP_KEY`. Sans Docker, `echo "base64:$(openssl rand -base64 32)"` produit une clé du même format.

Générez les mots de passe des bases :

```bash
openssl rand -hex 24
```

Autres variables utiles :

| Variable | Rôle | Défaut |
|---|---|---|
| `APP_URL` | URL publique, utilisée dans le snippet et les e-mails | obligatoire |
| `PULSAMET_VERSION` | Tag de l'image. Fixez une version publiée en production | `latest` |
| `PULSAMET_IMAGE` | Image à exécuter | `ghcr.io/pulsamet/pulsamet` |
| `PULSAMET_BIND` / `PULSAMET_PORT` | Adresse et port publiés par l'application | `127.0.0.1` / `8000` |
| `TRUSTED_PROXIES` | Proxies autorisés à transmettre l'IP du visiteur | `127.0.0.1,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16` |
| `PULSAMET_REGISTRATION` | Inscription publique (`true` ou `false`) | `false` |
| `PULSAMET_RETENTION_DAYS` | Conservation des événements, `0` pour ne jamais purger | `90` |
| `GEOIP_DATABASE` | Chemin, dans le conteneur, de la base `.mmdb` de géolocalisation, vide pour la désactiver | base DB-IP intégrée |
| `GEOIP_ASN_DATABASE` | Chemin, dans le conteneur, de la base `.mmdb` des opérateurs réseau, qui sert à repérer les visites venues d'un hébergeur, vide pour la désactiver | base DB-IP intégrée |

## 3. Démarrer

```bash
docker compose up -d
```

Au démarrage, le conteneur `app` applique les migrations PostgreSQL (`pulsamet migrate --force`) puis celles de ClickHouse (`pulsamet clickhouse:migrate`). Il lance ensuite le serveur web, le worker (`queue:work`) et le planificateur (`schedule:work`). Les bases ne publient aucun port.

Vérifiez l'état :

```bash
docker compose ps
curl -fsS http://127.0.0.1:8000/up
```

## 4. Premier lancement

Ouvrez l'instance : tant qu'aucun compte n'existe, l'interface redirige vers `/setup`, où vous créez le premier administrateur. Gardez `PULSAMET_REGISTRATION=false` sauf si vous voulez autoriser l'inscription publique.

## 5. Reverse proxy HTTPS

Le port de l'application n'écoute que sur `127.0.0.1` par défaut : seul un proxy sur la même machine y accède.

Caddy (`Caddyfile`), qui obtient le certificat automatiquement :

```caddyfile
analytics.example.com {
    reverse_proxy 127.0.0.1:8000
}
```

nginx (le certificat est à gérer séparément, par exemple avec certbot) :

```nginx
server {
    listen 443 ssl;
    server_name analytics.example.com;
    # ssl_certificate et ssl_certificate_key à renseigner

    location / {
        proxy_pass http://127.0.0.1:8000;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

### TRUSTED_PROXIES

Pulsamet utilise l'IP du visiteur uniquement pour calculer la clé visiteur (voir `docs/privacy.md`) et le pays. Il ne lit `X-Forwarded-For` que si la connexion vient d'un proxy listé dans `TRUSTED_PROXIES`. Avec un proxy sur la même machine, la valeur par défaut convient. Depuis un conteneur Docker, la connexion arrive en général depuis le réseau Docker : les plages privées par défaut la couvrent. Si vous publiez le port à d'autres machines (`PULSAMET_BIND=0.0.0.0`), limitez la liste à l'adresse de votre proxy, sinon n'importe quel client de ces plages pourrait falsifier l'IP. Si la liste est mal réglée, tous les visiteurs peuvent apparaître avec l'IP du proxy.

## 6. Pays des visiteurs

Le pays est déterminé à la réception de chaque événement, dans cet ordre :

1. **En-tête d'un CDN.** Si un CDN placé devant l'instance a déjà géolocalisé le visiteur, Pulsamet reprend son résultat : `CF-IPCountry` (Cloudflare), `X-Vercel-IP-Country` (Vercel) ou `CloudFront-Viewer-Country` (AWS CloudFront). Ces en-têtes ne sont pris en compte que si la connexion vient d'un proxy listé dans `TRUSTED_PROXIES`. Comme pour `X-Forwarded-For`, votre proxy doit transmettre ces en-têtes tels que le CDN les a posés, et ne pas laisser passer ceux qu'un client enverrait directement.
2. **Base de géolocalisation locale.** L'image embarque la base gratuite [DB-IP IP to Country Lite](https://db-ip.com/db/download/ip-to-country-lite) (licence CC BY 4.0), dans la version du mois de construction de l'image. Elle est interrogée localement, sans appel à un service externe. L'interface affiche la mention « Géolocalisation IP par DB-IP » exigée par la licence.

Pour utiliser une autre base au format `.mmdb`, par exemple MaxMind GeoLite2 Country ou City (un compte MaxMind est nécessaire), montez-la dans les conteneurs et indiquez son chemin dans `.env` :

```
GEOIP_DATABASE=/geoip/GeoLite2-Country.mmdb
```

Dans un fichier `compose.override.yaml` à côté de `compose.yaml` (le service `app` traite la collecte) :

```yaml
services:
    app:
        volumes:
            - ./geoip:/geoip:ro
```

Puis `docker compose up -d`. Une base montée ainsi doit être mise à jour par vos soins ; la base intégrée l'est à chaque nouvelle version de l'image.

Pour désactiver la base locale, laissez la variable vide : `GEOIP_DATABASE=`. Seuls les en-têtes des CDN restent alors utilisés.

## 7. SMTP (facultatif)

Le SMTP sert à l'e-mail de réinitialisation de mot de passe. Dans `.env` :

```
MAIL_MAILER=smtp
MAIL_HOST=smtp.example.com
MAIL_PORT=587
MAIL_ENCRYPTION=starttls
MAIL_USERNAME=utilisateur
MAIL_PASSWORD=secret
MAIL_FROM_ADDRESS=analytics@example.com
MAIL_FROM_NAME=Pulsamet
```

`MAIL_ENCRYPTION` accepte `starttls` (port 587 en général), `tls` (TLS implicite, port 465 en général) et `none`. Avec `MAIL_MAILER=log` (valeur par défaut de l'exemple), aucun e-mail n'est envoyé : utilisez la récupération locale décrite dans `docs/operations.md`.

Le gabarit de l'e-mail de réinitialisation est en anglais (voir les limites dans `docs/operations.md`).

## 8. Ajouter le script sur votre site

1. Dans l'interface, créez un site : donnez son nom et son domaine.
2. L'interface affiche le snippet à installer. Il a cette forme :

```html
<script defer src="https://analytics.example.com/pulsamet.js" data-site="IDENTIFIANT_PUBLIC"></script>
```

3. Collez-le dans le `<head>` de votre site. Le domaine de la page doit être le domaine du site (ou un domaine supplémentaire déclaré), sinon les événements sont ignorés.

Détails dans `docs/tracking.md`.
