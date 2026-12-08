# Compatibilité des sauvegardes Uptime Kuma

Les formats ci-dessous ont été testés sur des **fixtures reconstituées de mémoire** (`tests/fixtures`), **pas sur de vraies sauvegardes**. Les noms de colonnes et de clés JSON peuvent différer d'une version mineure à l'autre : essayer sur une vraie sauvegarde avant de s'y fier, et lire l'aperçu avant d'importer.

## Sources

| Source | Statut | Remarques |
|---|---|---|
| Export JSON « Backup » Kuma 1.x | Testé sur fixture | Moniteurs et notifications uniquement : ni historique, ni maintenances, ni pages de statut. |
| `kuma.db` SQLite Kuma 1.23 | Testé sur fixture reconstituée | Ouverture en lecture seule, `immutable`. Fournir un instantané cohérent : un fichier `-wal` voisin est ignoré. |
| `kuma.db` SQLite Kuma 2.0 | Testé sur fixture reconstituée | Les colonnes absentes d'un schéma sont détectées (`PRAGMA table_info`), pas supposées. |
| MariaDB / MySQL (Kuma 2.0 externe) | Non pris en charge | Un export vers SQLite ou JSON est à documenter côté utilisateur. |
| Autres versions (1.0 à 1.22, bêtas 2.0) | Non testé | Peut fonctionner, sans garantie. |

La version n'est lue que si la table `setting` contient une clé `version` : une vraie base Kuma n'en a généralement pas, le champ vaut alors `None`.

## Moniteurs

| Type Kuma | Résultat Pulsamet |
|---|---|
| `http` | HTTP |
| `keyword` | HTTP + contenu présent (`invertKeyword` : absent) |
| `json-query` | HTTP + assertion JSONPath, seulement si l'expression est un chemin simple (`a.b[0]`). Les expressions JSONata (`$sum(...)`, filtres) sont incompatibles. Opérateurs 2.0 `==`, `!=`, `<`, `<=`, `>`, `>=` reconnus, `contains` incompatible. |
| `port` | TCP |
| `ping` | ICMP |
| `dns` | DNS pour A, AAAA, CNAME, MX, TXT, NS. Résolveur : adresse IP, port du moniteur (53 à défaut). Valeur attendue et conditions 2.0 non importées. |
| `group` | Groupe (pas une vérification) |
| tous les autres (`docker`, `push`, `websocket-upgrade`, `mqtt`, bases de données, `grpc-keyword`, `real-browser`, etc.) | Incompatible, jamais converti en HTTP |

Cas incompatibles pour un moniteur HTTP : méthode hors GET/HEAD/POST/PUT/PATCH/DELETE, en-têtes illisibles, corps non JSON ou encodage `form`/`xml`, authentification autre que basique (NTLM, mTLS, OAuth2), codes acceptés hors format `200` ou `200-299`, `upsideDown`.

Avertissements (le moniteur reste importable) : `ignoreTls` (Pulsamet vérifie toujours TLS), alerte d'expiration du certificat, proxy, `resendInterval`, étiquettes, conditions, redirections au-delà de 10.

Les secrets sont signalés par leur nom (`basic_auth_pass`, `header:Authorization`, `url` si l'URL embarque des identifiants) et n'apparaissent jamais dans `report()` ni dans `Debug`.

## Notifications

Discord, Telegram, Slack, webhook et SMTP (destinataires uniquement : les identifiants SMTP de Kuma ne sont pas repris). Tous les autres types sont incompatibles et leurs réglages ne sont pas conservés. Le secret HMAC des webhooks est à générer côté Pulsamet.

## Maintenances (SQLite uniquement)

`single` et `recurring-weekday` sont importables ; `manual`, `cron`, `recurring-interval` et `recurring-day-of-month` sont incompatibles. Le fuseau `SAME_AS_SERVER` n'est résolu que si la base contient le réglage `serverTimezone`. Les fuseaux ne sont pas validés contre la base IANA, seulement vérifiés dans leur forme.

## Historique (SQLite uniquement)

Les `max_heartbeats` battements les plus récents sont conservés, le reste est signalé par `heartbeats_truncated`. Le message (`msg`) n'est jamais lu. Les lignes dont le statut n'est pas 0 à 3 ou dont la date est invalide sont écartées sans signalement individuel.

## Pages de statut (SQLite uniquement)

Slug, titre, description, publication, groupes et moniteurs ordonnés. Le mot de passe d'une page protégée n'est pas importé (avertissement). Domaines personnalisés, thème, CSS et pied de page ne sont pas importés.
