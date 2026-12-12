export function urlWith(url: string, changes: Record<string, string | null>): string {
    const [path = '', query = ''] = url.split('?');
    const params = new URLSearchParams(query);

    for (const [key, value] of Object.entries(changes)) {
        if (value === null) {
            params.delete(key);
        } else {
            params.set(key, value);
        }
    }

    const search = params.toString();

    return search ? `${path}?${search}` : path;
}

export function pageAddress(path: string, query: string): string {
    return query === '' ? path : `${path}?${decodeURIComponent(query.replaceAll('+', ' '))}`;
}
