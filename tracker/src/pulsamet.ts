type Props = Record<string, unknown>;

interface Payload {
    site: string;
    id: string;
    type: 'pageview' | 'custom';
    name?: string;
    url: string;
    ref?: string;
    lang?: string;
    w?: number;
    bot?: Signal;
    props?: Props;
}

type Signal = 'webdriver' | 'phantom' | 'nightmare' | 'selenium' | 'headless' | 'idle';
type Draft = Omit<Payload, 'site' | 'id' | 'lang' | 'w' | 'bot'>;

type Method = 'track' | 'pageview' | 'consent';

export interface Pulsamet {
    (method: Method, ...args: unknown[]): void;
    track(name: string, props?: Props): void;
    pageview(): void;
    consent(granted: boolean): void;
}

type Win = Window & typeof globalThis & { pulsamet?: Pulsamet & { q?: ArrayLike<unknown>[] } };

const RETRY_DELAY_MS = 1000;
const LOCAL_HOSTS = ['localhost', '127.0.0.1', '[::1]'];
const INTERACTIONS = ['pointerdown', 'touchstart', 'keydown', 'wheel'];
// Un outil d'automatisation déplace la souris d'un coup ou presque : seul un vrai trajet compte.
const MOVE_DISTANCE_PX = 150;
const MOVE_DURATION_MS = 300;
const MAX_PENDING = 20;

function automation(win: Win): Signal | undefined {
    const globals = win as unknown as Record<string, unknown>;
    const has = (...names: string[]) => names.some((name) => globals[name] !== undefined);
    if (win.navigator.webdriver === true) return 'webdriver';
    if (has('_phantom', 'callPhantom')) return 'phantom';
    if (has('__nightmare')) return 'nightmare';
    if (
        has('domAutomation', 'domAutomationController') ||
        Object.keys(win.document).some((key) => /^(\$cdc_|__selenium|__webdriver|__driver)/.test(key))
    ) {
        return 'selenium';
    }
    if (!win.screen?.width || win.navigator.languages?.length === 0) return 'headless';
    return undefined;
}

function uuid(win: Win): string {
    const { crypto } = win;
    if (typeof crypto?.randomUUID === 'function') {
        return crypto.randomUUID();
    }
    const bytes = new Uint8Array(16);
    if (typeof crypto?.getRandomValues === 'function') {
        crypto.getRandomValues(bytes);
    } else {
        for (let i = 0; i < 16; i++) bytes[i] = Math.floor(Math.random() * 256);
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

export function init(win: Win, script: HTMLScriptElement | null): void {
    try {
        start(win, script);
    } catch {
        // Le tracker ne doit jamais perturber la page hôte.
    }
}

function start(win: Win, script: HTMLScriptElement | null): void {
    const site = script?.getAttribute('data-site');
    if (!script || !site) return;

    const doc = win.document;
    const attr = (name: string) => script.getAttribute(`data-${name}`);
    const endpoint = attr('api') || new URL('/api/v1/p', script.src).href;
    const auto = attr('auto') !== 'false';
    const allowLocal = attr('allow-local') === 'true';
    let consent = attr('consent') !== 'required';
    let lastKey: string | null = null;
    let referrerSent = false;
    const signal = automation(win);
    // Les robots n'interagissent presque jamais avec la page : les événements attendent un geste
    // de la personne et, à défaut, partent comme passage de robot quand la page est quittée.
    let human = false;
    let reportedIdle = false;
    const pending: Payload[] = [];

    const ignored = () => {
        try {
            return win.localStorage.getItem('pulsamet:ignore') === 'true';
        } catch {
            return false;
        }
    };
    const blockedLocation = () =>
        !allowLocal && (win.location.protocol === 'file:' || LOCAL_HOSTS.includes(win.location.hostname));
    const canSend = () => consent && !ignored() && !blockedLocation();

    const post = (body: string, canRetry: boolean) => {
        win.fetch(endpoint, {
            method: 'POST',
            body,
            keepalive: true,
            headers: { 'Content-Type': 'text/plain' },
        }).catch(() => {
            if (canRetry) setTimeout(() => post(body, false), RETRY_DELAY_MS);
        });
    };

    // Pas de sendBeacon : EasyPrivacy bloque tout beacon tiers (`*$ping,third-party`) et la page
    // n'en sait rien, alors qu'un fetch avec keepalive part tout autant à la fermeture.
    const deliver = (payload: Payload) => post(JSON.stringify(payload), true);

    const send = (draft: Draft) => {
        const payload: Payload = {
            site,
            id: uuid(win),
            ...draft,
            lang: win.navigator.language,
            w: win.screen?.width,
            bot: signal,
        };
        if (human || signal) deliver(payload);
        else if (pending.length < MAX_PENDING) pending.push(payload);
    };

    const becomeHuman = () => {
        human = true;
        pending.splice(0).forEach(deliver);
    };

    const onInteraction = (event: Event) => {
        if (event.isTrusted && !human) becomeHuman();
    };

    let moveStartedAt: number | null = null;
    let lastPoint: { x: number; y: number } | null = null;
    let moveDistance = 0;

    const onPointerMove = (event: PointerEvent) => {
        if (!event.isTrusted || human) return;
        if (lastPoint) moveDistance += Math.hypot(event.clientX - lastPoint.x, event.clientY - lastPoint.y);
        lastPoint = { x: event.clientX, y: event.clientY };
        moveStartedAt ??= event.timeStamp;
        if (moveDistance >= MOVE_DISTANCE_PX && event.timeStamp - moveStartedAt >= MOVE_DURATION_MS) becomeHuman();
    };

    // Seulement à la fermeture de la page : un onglet passé en arrière-plan peut revenir, et la
    // personne qui interagit ensuite serait comptée à la fois comme robot et comme visite.
    const onLeave = () => {
        if (human || reportedIdle || !pending.length) return;
        reportedIdle = true;
        pending.forEach((payload) => deliver({ ...payload, bot: 'idle' }));
    };

    const sendPageview = () => {
        const { location } = win;
        lastKey = location.pathname + location.search;
        const payload: Draft = {
            type: 'pageview',
            url: location.href.replace(/#.*$/, ''),
        };
        if (!referrerSent && doc.referrer) payload.ref = doc.referrer;
        referrerSent = true;
        send(payload);
    };

    const prerendering = () => (doc.visibilityState as string) === 'prerender';

    const whenVisible = (callback: () => void) => {
        if (!prerendering()) {
            callback();
            return;
        }
        const onChange = () => {
            if (prerendering()) return;
            doc.removeEventListener('visibilitychange', onChange);
            callback();
        };
        doc.addEventListener('visibilitychange', onChange);
    };

    const autoPageview = () => {
        if (!canSend() || win.location.pathname + win.location.search === lastKey) return;
        whenVisible(() => {
            if (canSend()) sendPageview();
        });
    };

    const pageview = () => {
        if (!canSend()) return;
        whenVisible(() => {
            if (canSend()) sendPageview();
        });
    };

    const track = (name: string, props?: Props) => {
        if (typeof name !== 'string' || name === '' || !canSend()) return;
        const payload: Draft = {
            type: 'custom',
            name,
            url: win.location.href.replace(/#.*$/, ''),
        };
        if (props && typeof props === 'object') payload.props = props;
        send(payload);
    };

    const setConsent = (granted: boolean) => {
        consent = granted === true;
        if (consent && auto && lastKey === null) autoPageview();
    };

    const guarded =
        <A extends unknown[]>(fn: (...args: A) => void) =>
        (...args: A) => {
            try {
                fn(...args);
            } catch {
                // Le tracker ne doit jamais perturber la page hôte.
            }
        };

    const api = guarded((method: Method, ...args: unknown[]) => {
        if (method === 'track') track(args[0] as string, args[1] as Props | undefined);
        else if (method === 'pageview') pageview();
        else if (method === 'consent') setConsent(args[0] as boolean);
    }) as Pulsamet;
    api.track = guarded(track);
    api.pageview = guarded(pageview);
    api.consent = guarded(setConsent);

    if (!signal) {
        const interacted = guarded(onInteraction);
        INTERACTIONS.forEach((type) => win.addEventListener(type, interacted, { capture: true, passive: true }));
        win.addEventListener('pointermove', guarded(onPointerMove), { capture: true, passive: true });
        win.addEventListener('pagehide', guarded(onLeave));
    }

    const queued = win.pulsamet?.q;
    win.pulsamet = api;
    Array.from(queued ?? []).forEach((call) => {
        const [method, ...args] = Array.from(call);
        api(method as Method, ...args);
    });

    if (!auto) return;

    const patch = (name: 'pushState' | 'replaceState') => {
        const original = win.history[name];
        win.history[name] = function (this: History, ...args: Parameters<History['pushState']>) {
            const result = original.apply(this, args);
            guarded(autoPageview)();
            return result;
        };
    };
    patch('pushState');
    patch('replaceState');
    win.addEventListener('popstate', guarded(autoPageview));

    autoPageview();
}
