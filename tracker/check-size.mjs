import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

const LIMIT_BYTES = 5 * 1024;
const file = new URL('../public/pulsamet.js', import.meta.url);
const size = gzipSync(readFileSync(file), { level: 9 }).length;

console.log(`pulsamet.js: ${size} octets gzip (limite ${LIMIT_BYTES})`);
if (size > LIMIT_BYTES) {
    console.error('Le script de tracking dépasse la taille maximale.');
    process.exit(1);
}
