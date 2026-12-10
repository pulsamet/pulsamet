export function niceCeiling(maximum: number, maxTicks: number): number {
    const magnitude = 10 ** Math.floor(Math.log10(maximum));
    const step = [1, 2, 5, 10].map((factor) => factor * magnitude).find((candidate) => maximum / candidate <= maxTicks);

    return Math.ceil(maximum / (step ?? magnitude)) * (step ?? magnitude);
}

export function sampledPositions(count: number, maxLabels = 6): number[] {
    const labels = Math.min(count, maxLabels);

    return Array.from({ length: labels }, (_, index) =>
        labels === 1 ? 0 : Math.round((index / (labels - 1)) * (count - 1)),
    );
}

export function hoveredIndex(event: MouseEvent, count: number): number {
    const bounds = (event.currentTarget as SVGRectElement).getBoundingClientRect();
    const ratio = (event.clientX - bounds.left) / bounds.width;

    return count <= 1 ? 0 : Math.min(count - 1, Math.max(0, Math.round(ratio * (count - 1))));
}
