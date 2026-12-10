import type { Maintenance, Outage } from '@/types/dashboard';

export type Interval = 'day' | 'hour';

const MINIMUM_WIDTH = 3;

export interface Band<T> {
    item: T;
    from: number;
    to: number;
    left: number;
    width: number;
}

function localMs(value: string): number {
    return Date.parse(`${value.slice(0, 19).replace(' ', 'T')}Z`);
}

/** Position fractionnaire, en créneaux, d'une heure locale du site dans la courbe. */
function locator(buckets: string[], interval: Interval) {
    const first = buckets[0];
    const count = buckets.length;

    if (first === undefined) {
        return null;
    }

    const start = localMs(interval === 'hour' ? first : `${first.slice(0, 10)}T00:00:00`);
    const step = interval === 'hour' ? 3_600_000 : 86_400_000;

    return (value: string) => Math.min(count - 1, Math.max(0, (localMs(value) - start) / step));
}

export function bandsFor<T extends Outage | Maintenance>(
    items: T[],
    buckets: string[],
    interval: Interval,
    x: (position: number) => number,
    right: number,
): Band<T>[] {
    const locate = locator(buckets, interval);

    if (locate === null) {
        return [];
    }

    return items.map((item) => {
        const from = locate(item.startedAt);
        const to = item.endedAt === null ? buckets.length - 1 : locate(item.endedAt);
        const left = x(from);
        const width = Math.max(MINIMUM_WIDTH, x(to) - left);

        return { item, from, to, left: Math.min(left, right - width), width };
    });
}

export function indexesOf(times: string[], buckets: string[], interval: Interval): number[] {
    const locate = locator(buckets, interval);

    return locate === null ? [] : times.map((time) => Math.round(locate(time)));
}

export function bandsAt<T>(bands: Band<T>[], index: number): Band<T>[] {
    return bands.filter((band) => index >= band.from - 0.5 && index <= band.to + 0.5);
}

export function describeOutage(outage: Outage, format: (value: string) => string): string {
    const end = outage.endedAt === null ? 'en cours' : `à ${format(outage.endedAt)}`;

    return `Panne : ${outage.monitorName}, de ${format(outage.startedAt)} ${end}`;
}

export function describeMaintenance(window: Maintenance, format: (value: string) => string): string {
    return `Maintenance : ${window.title}, de ${format(window.startedAt)} à ${format(window.endedAt ?? window.startedAt)}`;
}
