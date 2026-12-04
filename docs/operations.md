# Exploitation

Toutes les commandes `docker compose` s'exécutent dans le répertoire qui contient `compose.yaml` et `.env`.

## Ce qu'il faut sauvegarder

- PostgreSQL : comptes, sites, tampon d'événements (`event_buffer`), état des visites. Volume `postgres`.
- ClickHouse : tous les événements analytiques au-delà de 24 heures. Volume `clickhouse`.
- Le fichier `.env`, en particulier `APP_KEY` (nécessaire pour déchiffrer les sessions et données chiffrées) et les mots de passe des bases.

## Sauvegardes intégrées

Les administrateurs gèrent les sauvegardes depuis la page **Sauvegardes** de l'interface :

- **Planification** : désactivée, quotidienne ou hebdomadaire, à l'heure et dans le fuseau choisis. Seules les N dernières sauvegardes automatiques sont gardées (7 par défaut). Si le serveur était arrêté à l'heure prévue, une seule sauvegarde est rattrapée au redémarrage.
- **Sauvegarder maintenant** : une sauvegarde manuelle, jamais supprimée automatiquement.
- **Restaurer** : remplace les comptes, les sites et les statistiques par ceux de la sauvegarde. Il faut saisir l'identifiant de la sauvegarde pour confirmer. Ce qui a été collecté depuis est perdu.

Le travail tourne dans le worker, une seule opération à la fois. Chaque sauvegarde est un dossier `AAAAMMJJ-HHMMSS` (heure UTC) du volume `backups`, monté dans `/app/storage/app/backups` :

- `postgres.dump` : `pg_dump` au format custom, sans les tables techniques (sessions, cache, file de travaux, mesures de ressources, réglages des sauvegardes). Une restauration ne déconnecte donc personne et garde la planification ;
- `clickhouse/<table>.native` : chaque table ClickHouse au format Native, non compressé ;
- `manifest.json` : version de Pulsamet et migrations appliquées.

Une sauvegarde ne se restaure que si ses migrations PostgreSQL et ClickHouse sont exactement celles de l'instance : après une mise à jour qui ajoute une migration, les sauvegardes antérieures restent listées mais ne sont plus restaurables depuis l'interface. Faites une nouvelle sauvegarde juste après chaque mise à jour.

La restauration charge d'abord les tables ClickHouse dans des copies, restaure PostgreSQL en une seule transaction, puis échange les tables : en cas d'échec, les données en place ne sont pas modifiées. L'envoi des événements vers ClickHouse est suspendu pendant ce temps.

Ces sauvegardes restent sur la même machine que les données. Copiez régulièrement le volume ailleurs :

```bash
docker run --rm -v pulsamet_backups:/backups -v "$PWD":/out alpine \
    tar czf /out/pulsamet-backups-$(date +%F).tar.gz -C /backups .
```

Pour restaurer sur une nouvelle machine, installez la même version de Pulsamet, recopiez le dossier de la sauvegarde dans le volume `backups`, puis restaurez-la depuis l'interface.

Le dossier peut être changé avec `PULSAMET_BACKUP_PATH`.

## Sauvegarde et restauration manuelles de PostgreSQL

Sans passer par l'interface, en ligne de commande :

```bash
docker compose exec -T postgres pg_dump -U pulsamet -d pulsamet -Fc > pulsamet-$(date +%F).dump
```

Restauration dans une base vide (arrêtez d'abord les services applicatifs pour qu'ils n'écrivent pas pendant la restauration) :

```bash
docker compose stop app
docker compose exec -T postgres pg_restore -U pulsamet -d pulsamet --clean --if-exists < pulsamet-2026-01-01.dump
docker compose up -d
```

Testez régulièrement la restauration sur une machine de test.

## Sauvegarde et restauration manuelles de ClickHouse

Deux méthodes. Aucune n'a été éprouvée dans ce dépôt : validez-la sur vos données avant de vous y fier.

### Méthode 1 : copie du volume, ClickHouse arrêté

Simple et sans configuration, au prix d'une courte interruption. Pendant l'arrêt, les événements s'accumulent dans `event_buffer` (voir plus bas) et sont transférés au redémarrage. La collecte reste disponible.

```bash
docker compose stop clickhouse
docker run --rm -v pulsamet_clickhouse:/data -v "$PWD":/backup alpine \
    tar czf /backup/clickhouse-$(date +%F).tar.gz -C /data .
docker compose start clickhouse
```

Le nom du volume est `<nom du projet>_clickhouse`, soit `pulsamet_clickhouse` avec le nom de projet `pulsamet` défini dans `compose.yaml` (vérifiez avec `docker volume ls`). Pour restaurer, arrêtez ClickHouse, videz le volume, extrayez l'archive dedans (`tar xzf ... -C /data`) et redémarrez.

### Méthode 2 : commande `BACKUP` de ClickHouse

ClickHouse sait sauvegarder une base à chaud avec `BACKUP DATABASE ... TO Disk(...)`. Elle exige qu'un disque de sauvegarde soit déclaré dans la configuration du serveur ClickHouse (fichier XML monté dans `/etc/clickhouse-server/config.d/`, avec un disque local dont le chemin figure dans `backups.allowed_disk` et `backups.allowed_path`). Le dépôt ne fournit pas cette configuration. Une fois le disque `backups` déclaré :

```bash
docker compose exec clickhouse clickhouse-client --user pulsamet --password "MOT_DE_PASSE_CLICKHOUSE" \
    --query "BACKUP DATABASE pulsamet TO Disk('backups', 'pulsamet-2026-01-01.zip')"
```

La restauration utilise `RESTORE DATABASE pulsamet FROM Disk('backups', '...')`. Consultez la documentation de ClickHouse 25.8 pour les options exactes. Si vous utilisez cette méthode, sortez l'archive de la machine.

## Mises à jour

1. Sauvegardez PostgreSQL et ClickHouse (bouton **Sauvegarder maintenant** de la page Sauvegardes). Il n'existe pas de retour arrière des migrations : en cas de problème après une migration, la seule voie est de restaurer la sauvegarde.
2. Lisez les notes de version.
3. Changez `PULSAMET_VERSION` dans `.env` pour la nouvelle version publiée (tags `x.y.z` et `x.y`, publiés avec chaque tag `v*`).
4. Appliquez :

```bash
docker compose pull
docker compose up -d
```

Au démarrage, le conteneur `app` applique les migrations (`pulsamet migrate --force` puis `pulsamet clickhouse:migrate`) avant de lancer le serveur web, le worker et le planificateur.

Jusqu'à la 0.1.10, Pulsamet tournait dans quatre conteneurs (`app`, `worker`, `scheduler` et `migrate`). En passant à une version plus récente, reprenez le `compose.yaml` de la nouvelle version, puis lancez `docker compose up -d --remove-orphans` pour supprimer les anciens conteneurs. Les volumes de données ne changent pas.

## Récupération d'accès

Sans SMTP, ou si plus aucun administrateur ne peut se connecter, utilisez les commandes locales dans le conteneur.

Réinitialiser le mot de passe d'un utilisateur (mot de passe demandé de façon interactive, 12 caractères minimum) :

```bash
docker compose exec app pulsamet user:reset-password utilisateur@example.com
```

Avec l'option `--generate`, un mot de passe aléatoire est généré et affiché :

```bash
docker compose exec app pulsamet user:reset-password utilisateur@example.com --generate
```

Les sessions ouvertes de l'utilisateur sont déconnectées.

Créer un nouvel administrateur (options `--name` et `--email` facultatives, le mot de passe est demandé) :

```bash
docker compose exec app pulsamet user:create-admin --name "Nom" --email admin@example.com
```

Ajoutez `-it` si votre version de Compose n'alloue pas de terminal pour la saisie du mot de passe.

## Si ClickHouse est indisponible

La collecte continue : chaque événement est écrit dans la table `event_buffer` de PostgreSQL avant la réponse `202`. Le planificateur retente le transfert chaque seconde. Les lignes ne sont marquées comme transférées qu'après acceptation du lot par ClickHouse. Le tableau de bord ne peut pas afficher de données pendant la panne.

Une fois ClickHouse rétabli, le rattrapage est automatique. Pour le forcer et voir le nombre d'événements transférés :

```bash
docker compose exec app pulsamet events:flush
```

La commande vide le tampon par lots de 5 000 événements. Si la panne est longue, surveillez la taille de PostgreSQL : le tampon y grossit tant que ClickHouse ne répond pas.

Si une migration ClickHouse a échoué, relancez-la :

```bash
docker compose exec app pulsamet clickhouse:migrate
```

## Rétention

`PULSAMET_RETENTION_DAYS` (90 par défaut, `0` pour ne jamais supprimer) fixe la durée de conservation dans ClickHouse. Une tâche quotidienne supprime les événements plus anciens. Pour la lancer immédiatement après avoir changé la valeur :

```bash
docker compose exec app pulsamet events:purge
```

Avec `0`, la commande indique que la rétention est illimitée et ne supprime rien.

Tâches planifiées (planificateur du conteneur `app`) : transfert vers ClickHouse chaque seconde, nettoyage horaire du tampon (lignes transférées de plus de 24 heures, états de visite de plus de 2 jours, sels périmés), purge quotidienne selon la rétention.

## Arrêt propre

Le conteneur `app` exécute `pulsamet start`, qui fait tourner le serveur web (`serve`), le worker (`queue:work`) et le planificateur (`schedule:work`) comme trois processus, et relance au bout de 5 secondes celui qui s'arrêterait. `docker compose stop app` ou `docker compose down` les arrête proprement : chacun reçoit `SIGTERM` et dispose de 25 secondes pour finir son travail en cours. Un transfert interrompu en cours est sans conséquence : les lignes non confirmées restent dans le tampon, et un lot réinséré est dédoublonné par ClickHouse.

## Limites connues

- Laravel for Rust 0.2 est en beta : suivez les versions du framework et sauvegardez avant chaque mise à jour.
- Les filtres du tableau de bord s'appliquent par événement. Un filtre de page influence donc aussi le taux de rebond affiché.
- Les messages de validation et l'e-mail de réinitialisation de mot de passe sont en anglais. Le gabarit de l'e-mail peut être remplacé en copiant `resources/views/auth/reset-password.html` du paquet `laravel-rust` 0.2.0 (dans `~/.cargo/registry/src/.../laravel-rust-0.2.0/`) vers `resources/views/vendor/laravel/auth/reset-password.html` du projet. Le gabarit reçoit `url` et `minutes`. Dans l'image Docker, les vues sont copiées dans `/app/resources/views` : il faut donc reconstruire l'image ou monter votre fichier à cet emplacement (non vérifié).
- Le planificateur démarre ses tâches au début de chaque minute : après un (re)démarrage, le premier transfert vers ClickHouse peut attendre jusqu'à une minute, puis il a lieu chaque seconde.
- La page Temps réel ignore la période et les filtres. Les navigateurs, systèmes, langues et paramètres UTM ne sont pas utilisables comme filtres.
- Le chiffrement de l'historique de navigation (protection du bouton Précédent après déconnexion) n'est actif que si `APP_URL` commence par `https://`.
- Aucune mesure de performance n'a encore été faite (voir `docs/benchmarks.md`).
