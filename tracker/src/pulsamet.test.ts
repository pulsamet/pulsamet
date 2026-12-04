import { Window } from 'happy-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { init } from './pulsamet';

type TestWindow = InstanceType<typeof Window>;

function setup(
    options: {
        url?: string;
        attrs?: Record<string, string>;
        referrer?: string;
        prepare?: (w: TestWindow) => void;
        fetchImpl?: () => Promise<unknown>;
        human?: boolean;
    } = {},
) {
    const win = new Window({ url: options.url ?? 'https://shop.test/home?a=1#top' });
    if (options.referrer) Object.defineProperty(win.document, 'referrer', { value: options.referrer });
    const fetch = vi.fn<(url: string, init: { body: string }) => Promise<unknown>>(
        options.fetchImpl ?? (() => Promise.resolve({ ok: true })),
    );
    win.fetch = fetch as unknown as typeof win.fetch;
    Object.defineProperty(win.navigator, 'webdriver', { value: false, configurable: true });
    options.prepare?.(win);

    const script = win.document.createElement('script');
    script.setAttribute('src', 'https://analytics.client.test/pulsamet.js');
    script.setAttribute('data-site', 'SITE');
    for (const [name, value] of Object.entries(options.attrs ?? {})) script.setAttribute(`data-${name}`, value);

    init(win as never, script as never);
    if (options.human !== false) interact(win);

    const sent = () => fetch.mock.calls.map(([, init]) => JSON.parse((init as { body: string }).body));
    return { win, fetch, sent };
}

function interact(win: TestWindow, trusted = true) {
    const event = new win.Event('pointerdown');
    Object.defineProperty(event, 'isTrusted', { value: trusted });
    win.dispatchEvent(event);
}

function move(win: TestWindow, x: number, y: number, timeStamp: number) {
    const event = new win.Event('pointermove');
    Object.defineProperties(event, {
        isTrusted: { value: true },
        clientX: { value: x },
        clientY: { value: y },
        timeStamp: { value: timeStamp },
    });
    win.dispatchEvent(event);
}

function hide(win: TestWindow) {
    Object.defineProperty(win.document, 'visibilityState', { value: 'hidden', configurable: true });
    win.document.dispatchEvent(new win.Event('visibilitychange'));
}

function leave(win: TestWindow) {
    win.dispatchEvent(new win.Event('pagehide'));
}

describe('pulsamet tracker', () => {
    beforeEach(() => {
        vi.useFakeTimers();
    });

    afterEach(() => {
        vi.useRealTimers();
    });

    it('sends the initial pageview without fragment and posts to the script origin', () => {
        const { fetch, sent } = setup({ url: 'https://shop.test/home?a=1#top' });

        expect(fetch).toHaveBeenCalledTimes(1);
        expect(fetch.mock.calls[0][0]).toBe('https://analytics.client.test/api/v1/p');
        expect(fetch.mock.calls[0][1]).toMatchObject({
            method: 'POST',
            keepalive: true,
            headers: { 'Content-Type': 'text/plain' },
        });
        expect(sent()[0]).toMatchObject({ site: 'SITE', type: 'pageview', url: 'https://shop.test/home?a=1' });
        expect(sent()[0].id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    });

    it('does not duplicate pageviews on the same path and sends the referrer once', () => {
        const { win, sent } = setup({ referrer: 'https://search.test/?q=x' });

        win.history.pushState({}, '', '/home?a=1');
        win.history.replaceState({ step: 2 }, '', '/home?a=1#section');
        win.history.pushState({}, '', '/pricing');
        win.history.pushState({}, '', '/pricing');
        win.history.pushState({}, '', '/pricing#faq');

        expect(sent().map((event) => event.url)).toEqual(['https://shop.test/home?a=1', 'https://shop.test/pricing']);
        expect(sent()[0].ref).toBe('https://search.test/?q=x');
        expect(sent()[1]).not.toHaveProperty('ref');
    });

    it('waits for a real interaction before sending', () => {
        const { win, sent } = setup({ human: false });
        win.history.pushState({}, '', '/pricing');
        interact(win, false);
        expect(sent()).toHaveLength(0);

        interact(win);
        expect(sent().map((event) => event.url)).toEqual(['https://shop.test/home?a=1', 'https://shop.test/pricing']);
        expect(sent()[0]).not.toHaveProperty('bot');
    });

    it('takes a mouse movement as human only along a real path', () => {
        const { win, sent } = setup({ human: false });

        move(win, 0, 0, 0);
        move(win, 400, 300, 10);
        expect(sent()).toHaveLength(0);

        move(win, 100, 300, 50);
        move(win, 100, 320, 400);
        expect(sent()).toHaveLength(1);
        expect(sent()[0]).not.toHaveProperty('bot');
    });

    it('reports a page left without any interaction as idle', () => {
        const { win, sent } = setup({ human: false });

        leave(win);
        leave(win);

        expect(sent()).toMatchObject([{ type: 'pageview', bot: 'idle' }]);
    });

    it('counts a visitor who comes back to a hidden tab and interacts only once', () => {
        const { win, sent } = setup({ human: false });

        hide(win);
        interact(win);
        leave(win);

        expect(sent()).toHaveLength(1);
        expect(sent()[0]).not.toHaveProperty('bot');
    });

    it('flags browsers driven by automation tools without waiting', () => {
        const flagged = (prepare: (w: TestWindow) => void) => setup({ human: false, prepare }).sent()[0]?.bot;

        expect(flagged((w) => Object.defineProperty(w.navigator, 'webdriver', { value: true }))).toBe('webdriver');
        expect(flagged((w) => Object.assign(w, { callPhantom: () => {} }))).toBe('phantom');
        expect(flagged((w) => Object.assign(w.document, { $cdc_asdjflasutopfhvcZLmcfl_: {} }))).toBe('selenium');
        expect(flagged((w) => Object.defineProperty(w.navigator, 'languages', { value: [] }))).toBe('headless');
    });

    it('sends a pageview when the query changes', () => {
        const { win, sent } = setup();

        win.history.pushState({}, '', '/home?a=2');

        expect(sent().map((event) => event.url)).toEqual(['https://shop.test/home?a=1', 'https://shop.test/home?a=2']);
    });

    it('sends nothing until consent is granted when consent is required', () => {
        const { win, sent } = setup({ attrs: { consent: 'required' } });
        win.history.pushState({}, '', '/pricing');
        (win as never as { pulsamet: { track: (n: string) => void } }).pulsamet.track('signup');
        expect(sent()).toHaveLength(0);

        (win as never as { pulsamet: { consent: (g: boolean) => void } }).pulsamet.consent(true);
        expect(sent().map((event) => event.url)).toEqual(['https://shop.test/pricing']);

        (win as never as { pulsamet: { consent: (g: boolean) => void } }).pulsamet.consent(false);
        win.history.pushState({}, '', '/other');
        expect(sent()).toHaveLength(1);
    });

    it('replays the queue defined before the script loaded', () => {
        const { sent } = setup({
            attrs: { auto: 'false' },
            prepare: (win) => {
                const stub = function () {};
                (stub as never as { q: unknown[] }).q = [['track', 'signup', { plan: 'free' }], ['pageview']];
                (win as never as { pulsamet: unknown }).pulsamet = stub;
            },
        });

        expect(sent()).toMatchObject([
            { type: 'custom', name: 'signup', props: { plan: 'free' } },
            { type: 'pageview', url: 'https://shop.test/home?a=1' },
        ]);
    });

    it('does not send automatic pageviews when auto is false', () => {
        const { win, sent } = setup({ attrs: { auto: 'false' } });

        win.history.pushState({}, '', '/pricing');

        expect(sent()).toHaveLength(0);
    });

    it('retries once with the same event id after a network failure', async () => {
        const { fetch, sent } = setup({ fetchImpl: () => Promise.reject(new Error('offline')) });

        await vi.advanceTimersByTimeAsync(5000);

        expect(fetch).toHaveBeenCalledTimes(2);
        expect(sent()[1].id).toBe(sent()[0].id);
    });

    it('sends with fetch even when sendBeacon is available', () => {
        const sendBeacon = vi.fn(() => true);
        const { fetch } = setup({
            prepare: (win) => {
                Object.defineProperty(win.navigator, 'sendBeacon', { value: sendBeacon, configurable: true });
            },
        });

        expect(fetch).toHaveBeenCalledTimes(1);
        expect(sendBeacon).not.toHaveBeenCalled();
    });

    it('does not collect on localhost unless allowed', () => {
        expect(setup({ url: 'http://localhost:3000/' }).fetch).not.toHaveBeenCalled();
        expect(setup({ url: 'http://localhost:3000/', attrs: { 'allow-local': 'true' } }).fetch).toHaveBeenCalledTimes(
            1,
        );
    });

    it('does not collect when the ignore flag is set in localStorage', () => {
        const { fetch } = setup({
            prepare: (win) => win.localStorage.setItem('pulsamet:ignore', 'true'),
        });

        expect(fetch).not.toHaveBeenCalled();
    });
});
