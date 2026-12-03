import type { EventPropertyRow } from '@/types/dashboard';

export interface PropertySummary {
    key: string;
    occurrences: number;
    distinctValues: number;
    isIdentifier: boolean;
    values: { value: string; occurrences: number }[];
}

const IDENTIFIER_KEY = /(^|[_\s-])id$/i;
const IDENTIFIER_VALUE = /^(\d+|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;

/** Regroupe les lignes par propriété ; les identifiants, peu parlants, passent après les autres. */
export function summarizeProperties(rows: EventPropertyRow[]): PropertySummary[] {
    const byKey = new Map<string, PropertySummary>();

    for (const row of rows) {
        const summary = byKey.get(row.key) ?? {
            key: row.key,
            occurrences: row.keyOccurrences,
            distinctValues: row.keyValues,
            isIdentifier: false,
            values: [],
        };
        summary.values.push({ value: row.value, occurrences: row.occurrences });
        byKey.set(row.key, summary);
    }

    const summaries = [...byKey.values()].map((summary) => ({
        ...summary,
        isIdentifier:
            IDENTIFIER_KEY.test(summary.key) ||
            (summary.distinctValues > 1 && summary.values.every(({ value }) => IDENTIFIER_VALUE.test(value))),
    }));

    return summaries.sort((a, b) => Number(a.isIdentifier) - Number(b.isIdentifier));
}

export function displayValue(value: string): string {
    if (value === 'true') return 'Oui';
    if (value === 'false') return 'Non';

    return value === '' ? '(vide)' : value;
}
