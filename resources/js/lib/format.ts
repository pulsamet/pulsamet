const numberFormat = new Intl.NumberFormat('fr-FR');
const decimalFormat = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 });

let regionNames: Intl.DisplayNames | null | undefined;

export function formatNumber(value: number): string {
    return numberFormat.format(value);
}

const BYTE_UNITS = ['o', 'Ko', 'Mo', 'Go', 'To'];

export function formatBytes(bytes: number): string {
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
        value /= 1024;
        unit += 1;
    }

    return `${decimalFormat.format(value)} ${BYTE_UNITS[unit]}`;
}

export function formatPercent(value: number): string {
    return `${decimalFormat.format(value)} %`;
}

export function formatDuration(totalSeconds: number): string {
    const seconds = Math.round(totalSeconds);
    const pad = (value: number) => String(value).padStart(2, '0');

    if (seconds < 60) {
        return `${seconds} s`;
    }

    if (seconds < 3600) {
        return `${Math.floor(seconds / 60)} min ${pad(seconds % 60)} s`;
    }

    return `${Math.floor(seconds / 3600)} h ${pad(Math.floor((seconds % 3600) / 60))} min`;
}

/** Relative change in percent, or null when there is nothing to compare with. */
export function changeBetween(current: number, previous: number): number | null {
    if (previous === 0) {
        return current === 0 ? 0 : null;
    }

    return ((current - previous) / previous) * 100;
}

export function formatChange(change: number | null): string {
    if (change === null) {
        return 'Nouveau';
    }

    const sign = change > 0 ? '+' : '';

    return `${sign}${decimalFormat.format(change)} %`;
}

export function formatDate(value: string, options: Intl.DateTimeFormatOptions = { dateStyle: 'long' }): string {
    const [year, month, day] = value.split('-').map(Number);

    return new Date(year ?? 1970, (month ?? 1) - 1, day ?? 1).toLocaleDateString('fr-FR', options);
}

export function formatBucket(bucket: string, interval: 'day' | 'hour', long = false): string {
    const date = bucket.slice(0, 10);

    if (interval === 'hour') {
        const hour = `${bucket.slice(11, 13)} h`;

        return long ? `${formatDate(date, { day: 'numeric', month: 'long' })}, ${hour}` : hour;
    }

    return long
        ? formatDate(date, { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric' })
        : formatDate(date, { day: 'numeric', month: 'short' });
}

export function countryName(code: string): string {
    if (code === '' || code === 'ZZ') {
        return 'Inconnu';
    }

    if (regionNames === undefined) {
        try {
            regionNames = new Intl.DisplayNames('fr', { type: 'region' });
        } catch {
            regionNames = null;
        }
    }

    try {
        return regionNames?.of(code) ?? code;
    } catch {
        return code;
    }
}

export function formatClock(timestamp: number, timeZone: string): string {
    return new Date(timestamp).toLocaleTimeString('fr-FR', { timeStyle: 'medium', timeZone });
}

export function formatDateTime(timestamp: number, timeZone: string): string {
    return new Date(timestamp).toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short', timeZone });
}

/** Date et heure d'une valeur locale sans décalage, comme `2026-03-04T13:20:00`. */
export function formatLocalDateTime(value: string): string {
    return new Date(value).toLocaleString('fr-FR', {
        day: 'numeric',
        month: 'short',
        hour: '2-digit',
        minute: '2-digit',
    });
}

const deviceNames: Record<string, string> = { desktop: 'Ordinateur', mobile: 'Mobile', tablet: 'Tablette' };

export function deviceName(device: string): string {
    return deviceNames[device] ?? 'Appareil inconnu';
}
