# API serveur

L'API serveur permet à votre backend (PHP, Laravel, Node…) d'envoyer des événements à Pulsamet : une inscription, un paiement validé, un formulaire traité. Ces événements ne passent pas par le navigateur. Ils ne sont donc ni bloqués par les bloqueurs de publicité ni perdus si la personne ferme la page.

## Clé secrète

Dans l'interface, ouvrez les réglages du site, section « API serveur », puis cliquez sur « Générer une clé ». La clé (`psk_…`) n'est affichée qu'une fois : Pulsamet n'en garde qu'une empreinte. Rangez-la dans la configuration de votre backend, jamais dans du code envoyé au navigateur.

« Régénérer » remplace la clé et « Révoquer » la supprime : l'ancienne clé cesse de fonctionner immédiatement. Seuls les administrateurs et les gestionnaires du site peuvent gérer la clé.

## Envoyer un événement

```http
POST /api/v1/events
Authorization: Bearer psk_...
Content-Type: application/json
```

| Champ | Obligatoire | Rôle |
|---|---|---|
| `url` | oui | URL de la page concernée. Son domaine doit être accepté par le site, comme pour le script. |
| `ip` | oui | Adresse IP du visiteur (IPv4 ou IPv6). |
| `user_agent` | oui | User-agent du navigateur du visiteur. |
| `type` | non | `custom` (par défaut) ou `pageview`. |
| `name` | pour `custom` | Nom de l'événement, 120 caractères au maximum. |
| `props` | non | Propriétés de l'événement, avec les mêmes limites que pour le script. |
| `referrer` | non | Page de provenance. |
| `language` | non | Langue du visiteur, par exemple `fr-FR`. |
| `id` | non | UUID de l'événement. Envoyez le même UUID pour un renvoi : l'événement ne sera compté qu'une fois. |

L'IP et le user-agent servent, comme pour le script, à calculer la clé visiteur du jour, puis ils sont oubliés. Avec l'IP et le user-agent du navigateur, l'événement rejoint la visite que le script a ouverte : il apparaît dans le parcours de la session et compte dans les mêmes statistiques.

Réponses :

- `202` : événement accepté. C'est aussi la réponse pour un chemin exclu ou un robot (rangé dans l'onglet Bots), comme pour le script.
- `401` : clé absente, invalide ou révoquée.
- `422` : champ invalide (détail par champ dans `errors`) ou domaine de l'URL non accepté (détail dans `message`).
- `429` : plus de 6 000 requêtes par minute depuis la même IP.

## Exemple avec Laravel

Dans `config/services.php` :

```php
'pulsamet' => [
    'url' => env('PULSAMET_URL'),
    'key' => env('PULSAMET_SERVER_KEY'),
],
```

Puis, là où l'action a lieu :

```php
use Illuminate\Support\Facades\Http;

Http::withToken(config('services.pulsamet.key'))
    ->timeout(2)
    ->post(config('services.pulsamet.url').'/api/v1/events', [
        'name' => 'inscription',
        'url' => $request->fullUrl(),
        'ip' => $request->ip(),
        'user_agent' => $request->userAgent(),
        'props' => ['offre' => 'premium'],
    ]);
```

Pour ne pas ralentir la réponse à la personne, envoyez l'événement depuis un job en file d'attente ou après la réponse (`dispatch(...)->afterResponse()`), en relevant l'IP et le user-agent au moment de la requête.

`$request->ip()` ne renvoie la vraie IP du visiteur que si Laravel fait confiance à votre proxy (Cloudflare, nginx) : sinon, réglez les proxies de confiance de l'application. Sans la vraie IP, l'événement est bien compté mais forme une visite à part.

## Exemple en PHP sans framework

```php
$payload = json_encode([
    'name' => 'paiement',
    'url' => 'https://www.example.com/commande/merci',
    'ip' => $_SERVER['REMOTE_ADDR'],
    'user_agent' => $_SERVER['HTTP_USER_AGENT'] ?? '',
    'props' => ['montant' => '49'],
]);

$curl = curl_init('https://analytics.example.com/api/v1/events');
curl_setopt_array($curl, [
    CURLOPT_POST => true,
    CURLOPT_POSTFIELDS => $payload,
    CURLOPT_HTTPHEADER => [
        'Authorization: Bearer '.getenv('PULSAMET_SERVER_KEY'),
        'Content-Type: application/json',
    ],
    CURLOPT_RETURNTRANSFER => true,
    CURLOPT_TIMEOUT => 2,
]);
curl_exec($curl);
```

## Avec curl

```bash
curl -X POST https://analytics.example.com/api/v1/events \
  -H "Authorization: Bearer psk_..." \
  -H "Content-Type: application/json" \
  -d '{"name":"inscription","url":"https://www.example.com/inscription","ip":"203.0.113.7","user_agent":"Mozilla/5.0 ..."}'
```
