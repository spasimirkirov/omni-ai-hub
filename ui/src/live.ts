export const gigabytes = (bytes: number | null | undefined): string => (typeof bytes === 'number' ? `${(bytes / 2 ** 30).toFixed(1)} GB` : '–');
