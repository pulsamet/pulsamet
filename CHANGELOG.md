# Changelog

Les changements notables de chaque version de Pulsamet.

## 0.3.0 - 2026-12-23

### Nouveautés

- Intégration Cloudflare : un site peut se connecter à sa zone avec un token en lecture seule. Pulsamet importe toutes les 5 minutes les requêtes, les données servies, le cache, les codes HTTP, les pays et les événements de sécurité, uniquement pour les domaines du site, sous-domaines compris.
- Page « Cloudflare » dans le menu d'un site connecté : requêtes et visites comptées par Cloudflare (comparées aux visites Pulsamet), trafic dans le temps, statut de cache, codes HTTP avec le détail des erreurs 52x, pays et sécurité par action.
- Page d'impact d'un incident : un bloc montre ce que Cloudflare a vu pendant la panne (requêtes, erreurs 5xx et 52x, blocages), comparé aux quatre semaines précédentes.
- Alerte « connexion Cloudflare à refaire » sur les canaux des moniteurs du site quand le token cesse de fonctionner.
- Alertes croisées : « script de suivi cassé » quand Cloudflare voit des visites que le script ne reçoit plus, et « erreurs vues par les visiteurs » quand Cloudflare renvoie trop d'erreurs 5xx, même si les moniteurs sont verts.
- Alertes de panne enrichies : visiteurs actifs au moment de la panne, puis visites perdues estimées et erreurs Cloudflare au retour.
- Page d'un moniteur : le temps de réponse réel de votre serveur pour les visiteurs, mesuré par Cloudflare, à côté de celui de la sonde.
- Graphiques : pannes et maintenances sur la courbe des visites et sur les graphiques Cloudflare, pics d'erreurs Cloudflare sur la courbe des visites.
- Vue d'ensemble : couverture du script, la part des visites Cloudflare que Pulsamet a aussi vues.
- Le résumé hebdomadaire devient un rapport par site : visites et leur évolution, pages et source principales, disponibilité, visites perdues et chiffres Cloudflare.
- Liste de contrôle dans les réglages d'un site (script, moniteur, certificat, domaine, alertes, Cloudflare), avec un compteur sur la liste des sites. Un moniteur qui passe par Cloudflare y est signalé.
- Paramètres des pages : une visite sur `/listes?scope=mine` s'affiche avec ses paramètres dans le temps réel, les sessions et les événements, et dans un nouveau tableau « Pages avec paramètres ». Les valeurs sensibles (jetons, e-mails, codes...) sont masquées avant l'enregistrement. Les visites déjà enregistrées restent sans paramètres.
- Documentation : page « Cloudflare » (création du token, sous-domaines, statistiques importées, alertes croisées, confidentialité), rapport hebdomadaire et liste de contrôle.

### Améliorations

- Moins de processeur au repos : les contrôles de santé de Docker passent de 5 à 30 secondes. Ils représentaient environ 70 % du CPU de PostgreSQL et de ClickHouse. Le nouveau `compose.yaml` demande Docker 25 ou plus récent.
- Page « Ressources » : la mémoire de ClickHouse ne compte plus le cache disque de Linux, que le système libère au besoin. Elle affichait plus de 500 Mo pour environ 75 Mo utilisés.
- Laravel for Rust passe de la version 0.2 à la version 0.5. Les tentatives de connexion en IPv6 sont comptées par réseau, plus par adresse. Un utilisateur qui avait coché « Rester connecté » devra se reconnecter une fois à la fin de sa session.

### Corrections

- Documentation : un lien vers une section accentuée de la même page y mène bien.
- Le séparateur de l'en-tête est centré.

## 0.2.2 - 2026-12-09

### Nouveautés

- Alertes Discord : chaque alerte arrive dans un encart coloré avec la cause, la cible, la durée et les heures affichées dans le fuseau de chaque lecteur.
- Le résumé hebdomadaire peut aussi être envoyé sur un canal Discord.
- Nouveaux canaux d'alerte : ntfy, Gotify, Microsoft Teams et Pushover. Une panne y part en priorité haute.
- Création d'un moniteur : choisir un site remplit l'adresse à surveiller avec celle du site, tant qu'aucune adresse n'a été saisie.
- Pause de tout un site : dans la liste des moniteurs filtrée sur un site, le bouton « Tout le site » met en pause ou reprend tous ses moniteurs, et mène à la planification d'une maintenance pour le site. Disponible aussi dans l'API.
- Documentation : nouvelle page « Monitoring » qui explique les types de moniteur, les tentatives avant une panne, les seuils d'alerte, la pause, les maintenances, les pages de statut et les réglages du serveur.

### Corrections

- Une panne pendant une maintenance prévue ne marque plus le site en rouge dans le sélecteur ni dans le bandeau des statistiques.
- La section « Accès API » du Monitoring est visible de tous les utilisateurs, plus seulement des administrateurs.
- La première alerte d'expiration de certificat part à 21 jours au lieu de 30 : un certificat renouvelé automatiquement ne déclenche plus de fausse alerte juste avant son renouvellement.

## 0.2.1 - 2026-12-09

### Nouveautés

- Monitoring : nouveau type « Tâche planifiée » (heartbeat). Votre cron ou script appelle son adresse à chaque exécution ; sans signal dans la période prévue, augmentée d'un délai de grâce, le moniteur passe en panne.
- Alerte de lenteur : au-delà d'un seuil de temps de réponse sur trois contrôles d'affilée, le moniteur est signalé lent et une alerte part.
- Résumé hebdomadaire chaque lundi matin, à activer sur un canal d'alerte de type e-mail.
- Pause pour une durée choisie, dans l'interface comme dans l'API (`minutes`) : le moniteur reprend tout seul.
- La cause d'une panne est expliquée en clair (code HTTP, erreur DNS, délai dépassé...) dans la fiche, les alertes et l'API.
- Statistiques du site : bandeau et zones grisées sur le graphique pendant les pannes, point rouge dans le sélecteur de site quand un moniteur du site est en panne.
- Liste des moniteurs : bande de disponibilité des 30 derniers jours, actualisation automatique toutes les 30 secondes.
- La fiche d'un moniteur s'actualise toute seule et résume les échéances du certificat et du nom de domaine.
- Proposition de créer un moniteur à la création d'un site, et raccourci pour créer la page de statut d'un site.
- Création d'un moniteur simplifiée ; un nouveau canal d'alerte est proposé par défaut pour les prochains moniteurs.
- Les administrateurs sont prévenus quand une nouvelle version est publiée : pastille « Mise à jour » et notes de version dans la page Nouveautés. La vérification quotidienne auprès de GitHub se coupe avec `PULSAMET_UPDATE_CHECK=false`.
- Documentation : page dédiée à l'API Monitoring, blocs de code colorés.

### Corrections

- Les erreurs DNS « domaine inexistant » et « serveur en échec » n'avaient pas de libellé.
- Le formulaire de moniteur affichait une case « Moniteur actif » sans effet.

### Mise à jour

- Les nouvelles migrations s'appliquent au démarrage. Le résumé hebdomadaire part par e-mail : il demande un envoi d'e-mails configuré.

## 0.2.0 - 2026-12-08

### Nouveautés

- Monitoring : surveillance de sites et de services en HTTP/HTTPS, ping (ICMP), port TCP et DNS, avec relances avant de déclarer une panne, incidents et historique des contrôles.
- Alertes de panne et de rétablissement par e-mail, Discord, Telegram, Slack ou webhook signé (HMAC), avec un bouton pour tester chaque canal.
- Alertes avant l'expiration du certificat TLS et du nom de domaine (RDAP).
- Statistiques par moniteur : disponibilité sur 24 h, 7, 30 et 90 jours, avec ou sans les maintenances, temps de réponse et percentiles P50, P95 et P99.
- Maintenances planifiées : les contrôles continuent mais les alertes sont suspendues.
- Pages de statut publiques, avec groupes de services, historique sur 90 jours, incidents récents et annonces.
- Estimation des visites perdues pendant un incident, en comparant avec les mêmes créneaux des quatre semaines précédentes.
- Import d'une sauvegarde Uptime Kuma (JSON ou SQLite) : aperçu, sélection, puis annulation possible de l'import.
- API authentifiée par jeton personnel `pmt_` pour gérer les moniteurs, canaux, maintenances, pages de statut et imports.
- Documentation intégrée à l'interface, dans la nouvelle section Documentation.

### Sécurité

- Les cibles des moniteurs et des webhooks sont filtrées : pas d'adresse privée, locale ou de métadonnées cloud par défaut.
- Les secrets (mots de passe, jetons, en-têtes sensibles) sont chiffrés et ne sont jamais renvoyés à l'interface ni à l'API.

### Performances

- L'application occupe environ trois fois moins de mémoire : elle utilise de nouveau l'allocateur du système, qui réserve beaucoup moins de mémoire par processus inactif.
- ClickHouse occupe moins de mémoire et de CPU au repos : threads internes réduits, journal d'erreurs interne et file d'insertions asynchrones désactivés, mémoire libérée rendue plus vite au système.
- Les contrôles HTTPS et les vérifications de nom de domaine ne relisent plus les certificats racine du système à chaque passage.

### Corrections

- La page Utilisation affichait un CPU trop élevé pour le planificateur : il est maintenant mesuré sur la minute entière.

### Mise à jour

- Reprenez le `compose.yaml` de cette version : il autorise le ping sans privilège dans le conteneur de l'application. Il contient aussi les nouveaux réglages de ClickHouse. Docker Compose ne les applique pas à un conteneur déjà créé : après `docker compose up -d`, lancez une fois `docker compose up -d --force-recreate clickhouse`. Les variables du monitoring sont décrites dans `.env.production.example`.

## 0.1.12 - 2026-12-05

### Corrections

- Une session qui ne contient qu'un événement personnalisé, par exemple envoyé par le serveur du site, n'est plus prise pour une session de 0 s : elle est affichée dans Sessions et n'est plus supprimée avec les sessions de 0 s.

## 0.1.11 - 2026-12-05

### Installation

- Pulsamet tourne maintenant dans trois conteneurs au lieu de six : l'application, PostgreSQL et ClickHouse. Le conteneur de l'application applique les migrations, puis fait tourner le serveur web, le worker et le planificateur, et relance celui qui s'arrêterait.
- Passage à Laravel for Rust 0.2.

### Performances

- Le transfert des événements vers ClickHouse se fait dans le serveur web : le planificateur ne garde plus un processus actif en permanence.
- Les fichiers versionnés de l'interface sont mis en cache un an par le navigateur et le CDN.
- Le programme est plus léger d'un tiers, sans les pilotes SQLite, Redis et SQS qui ne servaient pas.

### Mise à jour

- Reprenez le `compose.yaml` de cette version, puis lancez `docker compose up -d --remove-orphans` pour supprimer les anciens conteneurs `worker`, `scheduler` et `migrate`. Les données ne changent pas.

## 0.1.10 - 2026-12-04

### Nouveautés

- Utilisateurs et rôles : des administrateurs, et pour chaque site des gestionnaires ou des lecteurs, invités par lien.
- Sauvegardes intégrées : sauvegarde manuelle ou planifiée (chaque jour ou chaque semaine, avec le nombre de copies à garder) et restauration depuis l'interface. Elles couvrent PostgreSQL et ClickHouse.
- API serveur : un backend peut envoyer des événements avec une clé secrète `psk_` propre à chaque site.
- Page Temps réel refaite : visiteurs présents, classements en direct, graphique comparé à la veille et fil des événements, où ceux envoyés par un serveur sont marqués.
- Page Nouveautés dans l'administration, pour lire ce changelog.

### Robots

- Les robots sont rangés à part, dans un nouvel onglet Bots, et ne faussent plus les statistiques.
- Le script n'envoie les événements qu'après un vrai geste de la personne : clic, toucher, molette, clavier, ou vrai trajet de souris. Une page fermée sans geste est classée « Sans interaction ».
- Les navigateurs pilotés par un programme (webdriver, Selenium, PhantomJS...) sont repérés.
- Les visites venues d'un hébergeur (AWS, Google Cloud, Azure, OVH, Hetzner, Scaleway, DigitalOcean...) sont classées sous « Hébergeur : » suivi de l'opérateur.
- Pour chaque passage de robot, l'onglet Bots affiche le user-agent, avec un bouton pour le copier, et l'adresse IP, pour pouvoir bloquer le robot. Ils sont conservés pendant la même durée que les statistiques.

### Interface

- Les pages d'administration sont regroupées sous un seul lien, avec des onglets.
- Le dernier site consulté est retenu en dehors des pages de site, par exemple dans l'administration.
- Les blocs placés côte à côte ont toujours la même hauteur.

### Mise à jour

- Reprenez le `compose.yaml` de cette version : il ajoute le volume `backups`.
- L'image passe sur Debian slim pour embarquer `pg_dump` et `pg_restore` de PostgreSQL 18. Elle est plus lourde.
- L'image embarque la base DB-IP ASN Lite. La variable `GEOIP_ASN_DATABASE` permet d'en indiquer une autre, ou de désactiver la détection des hébergeurs si elle est vide.

## 0.1.2 - 2026-12-03

### Nouveautés

- Page Ressources : mémoire et CPU des processus, taille des bases et événements en attente.
- Sélecteur de site avec recherche et favicon de chaque site.
- Fuseau horaire à choisir dans une liste avec recherche.
- Événements : les propriétés sont présentées en cartes, avec les dernières occurrences.

### Interface

- La version est affichée à côté du logo.
- Le détail d'une session est plus lisible.
- Les longues listes défilent dans leur bloc au lieu d'allonger la page.
- La mention DB-IP est placée sous les statistiques par pays.

### Mise à jour

- ClickHouse est allégé : sans journaux internes et avec des pools de threads réduits, il consomme beaucoup moins de mémoire et de CPU au repos.
- L'image est construite pour amd64 et arm64.
