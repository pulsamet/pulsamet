# Suivi des visites

## Installation du script

Dans l'interface, ouvrez les réglages du site pour copier son snippet :

```html
<script defer src="https://analytics.example.com/pulsamet.js" data-site="IDENTIFIANT_PUBLIC"></script>
```

Placez-le dans le `<head>` de chaque page. Le script est servi par votre instance en `/pulsamet.js`. Il n'utilise ni cookie ni stockage local pour identifier les visiteurs. Par défaut, il envoie une vue de page au chargement.

## Attributs

| Attribut | Rôle | Défaut |
|---|---|---|
| `data-site` | Identifiant public du site (obligatoire : sans lui le script ne fait rien) | - |
| `data-api` | URL complète du point de collecte | `/api/v1/p` sur l'origine du script |
| `data-auto` | `false` désactive les vues de page automatiques | actif |
| `data-consent` | `required` suspend tout envoi jusqu'à `pulsamet.consent(true)` | pas de blocage |
| `data-allow-local` | `true` autorise l'envoi depuis `localhost`, `127.0.0.1`, `[::1]` et `file:` | bloqué |

Le script n'envoie rien depuis `localhost` ni depuis un fichier local, sauf avec `data-allow-local="true"`. Il n'envoie rien non plus si `localStorage` contient `pulsamet:ignore` à `true` (utile pour exclure vos propres visites : `localStorage.setItem('pulsamet:ignore', 'true')` dans la console du navigateur).

## Applications monopage

Avec `data-auto` actif, le script détecte les changements d'URL (`history.pushState`, `history.replaceState` et `popstate`) et envoie une vue de page à chaque nouveau chemin ou nouveaux paramètres de requête. Aucun code supplémentaire n'est nécessaire avec un routeur classique. Avec `data-auto="false"`, appelez `pulsamet.pageview()` vous-même à chaque navigation.

## Événements personnalisés

```js
pulsamet.track('inscription', { plan: 'pro', places: 5 });
```

Le nom est obligatoire. Les propriétés sont facultatives. Pour appeler `pulsamet` avant que le script soit chargé, déclarez la file d'attente avant le snippet :

```html
<script>
    window.pulsamet = window.pulsamet || function () {
        (window.pulsamet.q = window.pulsamet.q || []).push(arguments);
    };
</script>
<script defer src="https://analytics.example.com/pulsamet.js" data-site="IDENTIFIANT_PUBLIC"></script>
```

Les appels mis en file sont rejoués au chargement du script, par exemple `pulsamet('track', 'inscription')`.

### Limites des propriétés

- 20 propriétés au maximum par événement (les suivantes sont ignorées).
- Clés de 1 à 40 caractères, composées de lettres ASCII, chiffres et `_`. Les autres clés sont ignorées.
- Valeurs texte, nombre ou booléen, converties en texte et tronquées à 200 caractères. Les objets, tableaux et valeurs nulles sont ignorés.
- Les valeurs qui ressemblent à une adresse e-mail sont rejetées. N'envoyez aucune donnée personnelle.

### Événements d'engagement

Les réglages du site permettent de lister des événements d'engagement. Une visite qui ne contient qu'une page vue et aucun de ces événements compte comme un rebond.

## Consentement

Avec `data-consent="required"`, le script n'envoie rien (ni vue de page, ni événement) tant que le consentement n'est pas accordé :

```js
pulsamet.consent(true);   // active l'envoi, et déclenche la vue de page automatique
pulsamet.consent(false);  // suspend l'envoi
```

Pulsamet ne fournit pas de bandeau de consentement. Voir `docs/privacy.md` pour ce qui est collecté.

## Campagnes UTM

Les paramètres `utm_source`, `utm_medium`, `utm_campaign`, `utm_term` et `utm_content` de l'URL de la page sont lus automatiquement, sans configuration :

```
https://example.com/offre?utm_source=newsletter&utm_medium=email&utm_campaign=noel
```

- Ils sont rattachés à toute la visite : ceux de la première page comptent pour les pages suivantes et les événements personnalisés de la même visite.
- Une arrivée avec d'autres paramètres UTM ou un autre référent ouvre une nouvelle visite, même moins de 30 minutes après la précédente.
- Un lien raccourci ou une redirection ne transmet pas de référent. Dans le tableau des sources, une visite sans référent mais avec `utm_source` apparaît sous cette source plutôt que sous « Direct ».
- `utm_source` et `utm_medium` sont mis en minuscules, pour que `Newsletter` et `newsletter` soient regroupés. Les autres gardent leur casse.
- La page Acquisition les répartit par campagne, source, medium, terme et contenu. Cliquer sur une valeur filtre tout le tableau de bord.

## Domaines autorisés et chemins exclus

Dans les réglages du site :

- Domaines : le domaine principal et des domaines supplémentaires. La comparaison ignore la casse et le préfixe `www.`. Un domaine de la forme `*.example.com` accepte `example.com` et tous ses sous-domaines. Les événements d'une page dont le domaine n'est pas listé sont ignorés.
- Chemins exclus : un motif par ligne, avec `*` comme joker (par exemple `/admin/*`). Les pages correspondantes ne sont pas comptées.

Le point de collecte répond `202` aux événements ignorés (robot, domaine non autorisé, chemin exclu, site inconnu), pour ne pas révéler la configuration du site. Les robots sont détectés d'après le user-agent (marqueurs comme `bot`, `spider`, `crawl`, `headless`, `lighthouse`, `slurp`, `preview`, ou user-agent vide) ou grâce aux indices que le script envoie dans le champ `bot` :

- `webdriver`, `phantom`, `nightmare`, `selenium`, `headless` : navigateur piloté par un programme (`navigator.webdriver`, traces de PhantomJS, Nightmare ou Selenium, écran absent ou aucune langue déclarée). L'événement part tout de suite avec cet indice.
- `idle` : la page a été quittée sans aucun geste de la personne. Le script garde en effet ses événements (20 au plus) jusqu'au premier vrai geste (clic, toucher, molette, touche du clavier, ou trajet de souris d'au moins 150 px sur 300 ms : un outil d'automatisation déplace la souris d'un coup). Une page quittée sans geste envoie ses événements avec `bot: "idle"`.

Le serveur range aussi parmi les robots les visites venues du réseau d'un hébergeur (AWS, Google Cloud, Azure, OVH, Hetzner, Scaleway, DigitalOcean...), d'après la base d'opérateurs réseau intégrée (`GEOIP_ASN_DATABASE`). Elles apparaissent dans l'onglet Bots sous le nom « Hébergeur : » suivi de l'opérateur. L'API serveur n'est pas concernée, puisque ses événements partent justement d'un serveur.

Les passages de robots sont exclus des statistiques et listés à part dans l'onglet Bots du site, avec le nom du robot, la page, le user-agent et l'adresse IP, pour pouvoir bloquer un robot sur le serveur ou le pare-feu. Les adresses sont floutées dans l'interface jusqu'à un clic. Elles sont conservées pour tous les passages, y compris « Sans interaction », qui peuvent venir d'une vraie personne. Ces passages sont supprimés au bout de la même durée de conservation que les statistiques.

## Limites techniques

- Corps d'une requête : 8 192 octets au maximum pour un événement (réponse `413` au-delà), 16 Kio pour la requête.
- Débit : 600 requêtes par minute et par IP sur le point de collecte `POST /api/v1/p`. L'ancienne adresse `POST /api/v1/collect` reste acceptée et partage la même limite.
- URL de page : 2 048 caractères au maximum. Seul le chemin de l'URL est stocké (1 024 caractères au maximum) : le fragment et les paramètres de requête sont écartés, à l'exception des paramètres `utm_*` qui sont extraits dans leurs propres champs.
- Le script tente un renvoi après un échec réseau, une seule fois, au bout d'une seconde.
- Un événement est identifié par un UUID : un renvoi du même événement est dédoublonné.
