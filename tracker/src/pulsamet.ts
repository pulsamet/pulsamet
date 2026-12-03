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
    props?: Props;
}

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

    const send = (payload: Omit<Payload, 'site' | 'id' | 'lang' | 'w'>) => {
        const body = JSON.stringify({
            site,
            id: uuid(win),
            ...payload,
            lang: win.navigator.language,
            w: win.screen?.width,
        } satisfies Payload);
        // Pas de sendBeacon : EasyPrivacy bloque tout beacon tiers (`*$ping,third-party`) et la page
        // n'en sait rien, alors qu'un fetch avec keepalive part tout autant à la fermeture.
        post(body, true);
    };

    const sendPageview = () => {
        const { location } = win;
        lastKey = location.pathname + location.search;
        const payload: Omit<Payload, 'site' | 'id' | 'lang' | 'w'> = {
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
        const payload: Omit<Payload, 'site' | 'id' | 'lang' | 'w'> = {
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
