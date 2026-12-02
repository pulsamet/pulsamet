import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite-plus';

export default defineConfig({
    root: fileURLToPath(new URL('.', import.meta.url)),
    publicDir: false,
    build: {
        outDir: '../public',
        emptyOutDir: false,
        target: 'es2020',
        minify: true,
        lib: {
            entry: 'src/main.ts',
            formats: ['iife'],
            name: 'Pulsamet',
            fileName: () => 'pulsamet.js',
        },
    },
});
