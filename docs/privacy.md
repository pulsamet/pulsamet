# Confidentialité

Ce document décrit ce que Pulsamet collecte et stocke. Il ne constitue pas un avis juridique : c'est à l'exploitant de l'instance d'évaluer ses obligations.

## Données collectées

Pour chaque événement (vue de page ou événement personnalisé) :

- Identifiant du site, identifiant de l'événement (UUID aléatoire), heure de réception.
- Domaine et chemin de la page (sans paramètres de requête ni fragment).
- Domaine du référent (pas l'URL complète) et paramètres `utm_source`, `utm_medium`, `utm_campaign`, `utm_term`, `utm_content`.
- Type d'appareil (déduit de la largeur d'écran ou du user-agent), navigateur et sa version majeure (par exemple « Chrome 131 »), système d'exploitation, langue du navigateur.
- Pays, déterminé par l'en-tête d'un CDN de confiance ou par la base de géolocalisation locale (DB-IP intégrée par défaut). Ni la région ni la ville ne sont conservées.
- Pour un événement personnalisé : son nom et ses propriétés (20 au maximum, valeurs ressemblant à une adresse e-mail rejetées).
- Une clé visiteur (voir ci-dessous) et un identifiant de visite.

## Données non collectées

- L'adresse IP n'est jamais stockée par Pulsamet, ni en base ni dans ClickHouse. Elle sert uniquement, en mémoire, au calcul de la clé visiteur et à la recherche du pays.
- Exception : pour chaque passage de robot, l'adresse IP et le user-agent sont conservés dans l'onglet Bots, pour permettre de bloquer le robot. C'est aussi le cas des passages « Sans interaction », qui peuvent venir d'une personne partie sans toucher la page : leur adresse IP est donc une donnée personnelle conservée. Dans l'interface, les adresses sont floutées jusqu'à un clic. Ces passages suivent la durée de conservation des statistiques.
- Le user-agent brut n'est pas stocké : seuls le navigateur, sa version majeure, le système et le type d'appareil le sont. Les versions complètes (« 131.0.6778.86 ») et les modèles d'appareil sont écartés, car ils rendraient un visiteur trop identifiable.
- Aucun cookie, aucun stockage navigateur pour identifier un visiteur. (Le script lit seulement la clé `pulsamet:ignore` de `localStorage`, que vous définissez vous-même pour exclure vos visites.)
- Pas de suivi d'un site à l'autre : la clé dépend de l'identifiant du site.

## Clé visiteur

La clé est `SHA-256(sel_du_jour, site_id, IP, user-agent)`, tronquée à 64 bits. Le sel est une valeur aléatoire générée pour chaque jour (jour UTC), conservée en base puis supprimée par la tâche horaire de nettoyage. Une fois le sel supprimé, il n'est plus possible de recalculer une clé à partir d'une IP.

Conséquences :

- Deux visiteurs avec la même IP et le même user-agent (même foyer, même entreprise derrière une adresse partagée) sont comptés comme un seul visiteur dans la journée.
- Un même visiteur dont l'IP ou le navigateur change en cours de journée est compté plusieurs fois.
- Il n'y a aucun suivi d'un jour à l'autre : le lendemain, le même visiteur reçoit une clé différente. Les visiteurs uniques sur plusieurs jours sont la somme des visiteurs uniques de chaque jour, pas un compte de personnes distinctes.
- Une visite est regroupée par clé visiteur : plus de 30 minutes sans événement, ou une nouvelle clé, ouvre une nouvelle visite. Une arrivée par un autre référent ou une autre campagne UTM en ouvre une aussi.
- La page Sessions montre le parcours de chaque visite (pages et événements dans l'ordre) et les autres visites portant la même clé ce jour-là. Comme la clé change chaque jour, ce regroupement s'arrête à la journée : aucun historique d'un visiteur ne peut être reconstitué d'un jour à l'autre. Un parcours ne contient que ce qui est listé plus haut (chemins, événements, propriétés) ; veillez à ne pas envoyer de données personnelles dans les propriétés d'événements.

## Conservation

- Événements : conservés dans ClickHouse pendant `PULSAMET_RETENTION_DAYS` jours (90 par défaut), supprimés ensuite par une tâche quotidienne. `0` désactive la suppression.
- Tampon d'événements dans PostgreSQL : les lignes transférées sont supprimées après 24 heures. Les lignes en attente restent tant que ClickHouse est indisponible.
- États de visite : supprimés après 2 jours d'inactivité. Sels quotidiens : seuls ceux d'aujourd'hui et de la veille sont conservés au maximum.
- Sauvegardes : elles contiennent les données jusqu'à leur suppression par vos soins. Appliquez-leur la même durée de conservation que celle que vous annoncez.

## Suppression d'un site

Supprimer un site dans l'interface supprime le site, puis lance une tâche en file (traitée par le service `worker`) qui supprime ses événements dans ClickHouse. Vérifiez que le worker tourne. Les sauvegardes déjà réalisées ne sont pas modifiées.

## Reverse proxy et logs

Les journaux d'accès de votre reverse proxy (Caddy, nginx) contiennent les adresses IP des visiteurs, ainsi que les URL et user-agents des requêtes, y compris celles vers `/api/v1/p`. Pulsamet n'a aucune action sur ces journaux. Réglez leur rotation et leur durée de conservation, ou désactivez-les pour le chemin de collecte si cela convient à votre situation.

## Base légale

Pulsamet est conçu pour limiter la collecte (pas de cookie, pas d'IP de visiteur stockée, pas de suivi inter-jours). La CNIL prévoit, sous conditions, une exemption de consentement pour la mesure d'audience. Ces conditions (finalité, durées de conservation, information des personnes, absence de recoupement avec d'autres traitements) doivent être vérifiées par l'exploitant au regard de sa configuration. Si vous avez besoin du consentement, utilisez `data-consent="required"` (voir `docs/tracking.md`).
