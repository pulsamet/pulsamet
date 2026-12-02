export interface Example {
    key: string;
    label: string;
    description: string;
    code: string;
}

const queue = `<script>
    window.pulsamet = window.pulsamet || function () {
        (window.pulsamet.q = window.pulsamet.q || []).push(arguments);
    };
</script>`;

/** Ready-to-paste examples built from the site's own snippet and engagement events. */
export function integrationExamples(snippet: string, engagementEvents: string): Example[] {
    const eventName = engagementEvents.split('\n')[0]?.trim() || 'inscription';
    const withAttribute = (attribute: string) => snippet.replace('></script>', ` ${attribute}></script>`);

    return [
        {
            key: 'event',
            label: 'Événement',
            description:
                'Envoie un événement personnalisé avec des propriétés facultatives (20 au maximum, valeurs texte, nombre ou booléen). N’envoyez aucune donnée personnelle.',
            code: `pulsamet.track('${eventName}', { plan: 'pro' });`,
        },
        {
            key: 'click',
            label: 'Clic',
            description: 'Mesure les clics sur un bouton ou un lien.',
            code: [
                "document.querySelector('#mon-bouton').addEventListener('click', () => {",
                `    pulsamet.track('${eventName}');`,
                '});',
            ].join('\n'),
        },
        {
            key: 'queue',
            label: 'Appel anticipé',
            description:
                'Le script est chargé en différé. Ce préambule permet d’appeler pulsamet avant son chargement : les appels sont rejoués ensuite.',
            code: [queue, snippet, '', '<script>', `    pulsamet('track', '${eventName}');`, '</script>'].join('\n'),
        },
        {
            key: 'consent',
            label: 'Consentement',
            description:
                'Avec data-consent="required", rien n’est envoyé avant l’accord du visiteur. Appelez pulsamet.consent depuis votre bandeau de consentement.',
            code: [
                withAttribute('data-consent="required"'),
                '',
                '<script>',
                '    // Quand le visiteur accepte :',
                '    pulsamet.consent(true);',
                '    // Quand il refuse ou retire son accord :',
                '    pulsamet.consent(false);',
                '</script>',
            ].join('\n'),
        },
        {
            key: 'spa',
            label: 'Application monopage',
            description:
                'Les changements d’URL (History API) sont détectés automatiquement. Pour envoyer les pages vues vous-même, désactivez la détection avec data-auto="false".',
            code: [
                withAttribute('data-auto="false"'),
                '',
                '<script>',
                '    // Après chaque changement de page de votre routeur :',
                '    pulsamet.pageview();',
                '</script>',
            ].join('\n'),
        },
        {
            key: 'local',
            label: 'Test en local',
            description:
                'Par défaut, rien n’est envoyé depuis localhost ou 127.0.0.1. Ajoutez cet attribut pour tester en développement, et déclarez le domaine local dans les paramètres.',
            code: withAttribute('data-allow-local="true"'),
        },
        {
            key: 'ignore',
            label: 'Exclure mes visites',
            description:
                'À exécuter dans la console du navigateur, sur votre site, pour ne plus compter vos propres visites depuis ce navigateur.',
            code: [
                "localStorage.setItem('pulsamet:ignore', 'true');",
                '',
                '// Pour compter à nouveau vos visites :',
                "localStorage.removeItem('pulsamet:ignore');",
            ].join('\n'),
        },
    ];
}
