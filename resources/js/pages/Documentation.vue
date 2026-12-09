<script setup lang="ts">
import AppLayout from '@/layouts/AppLayout.vue';
import { Head, Link, router } from '@inertiajs/vue3';

defineOptions({ layout: AppLayout });

type Navigation = { title: string; pages: { slug: string; label: string }[] }[];

defineProps<{
    navigation: Navigation;
    page: { slug: string; title: string; html: string; headings: { id: string; text: string }[] };
}>();

// Le contenu arrive en HTML : ses liens vers d'autres pages passent par Inertia pour garder la navigation sans rechargement.
const followInternalLink = (event: MouseEvent) => {
    const link = (event.target as HTMLElement).closest('a');
    const href = link?.getAttribute('href');
    if (!href?.startsWith('/docs/') || event.metaKey || event.ctrlKey || event.shiftKey) {
        return;
    }

    event.preventDefault();
    router.visit(href);
};
</script>

<template>
    <Head :title="`${page.title} - Documentation`" />

    <div class="grid gap-8 lg:grid-cols-[11rem_minmax(0,1fr)] xl:grid-cols-[11rem_minmax(0,1fr)_11rem]">
        <nav
            aria-label="Documentation"
            class="-mx-4 flex gap-1 overflow-x-auto px-4 pb-1 sm:-mx-6 sm:px-6 lg:sticky lg:top-6 lg:mx-0 lg:block lg:self-start lg:overflow-visible lg:p-0"
        >
            <div v-for="section in navigation" :key="section.title" class="contents lg:mb-5 lg:block lg:last:mb-0">
                <p class="mb-1.5 hidden px-2 text-xs font-medium text-muted-foreground lg:block">{{ section.title }}</p>
                <ul class="contents lg:block lg:space-y-0.5">
                    <li v-for="item in section.pages" :key="item.slug">
                        <Link
                            :href="`/docs/${item.slug}`"
                            :aria-current="item.slug === page.slug ? 'page' : undefined"
                            class="block rounded-md px-2 py-1.5 text-sm whitespace-nowrap text-muted-foreground transition-colors hover:bg-muted hover:text-foreground aria-[current=page]:bg-muted aria-[current=page]:font-medium aria-[current=page]:text-foreground"
                        >
                            {{ item.label }}
                        </Link>
                    </li>
                </ul>
            </div>
        </nav>

        <article class="min-w-0">
            <h1 class="text-2xl font-semibold tracking-tight">{{ page.title }}</h1>
            <div class="documentation mt-4" @click="followInternalLink" v-html="page.html" />
        </article>

        <aside v-if="page.headings.length" class="hidden xl:sticky xl:top-6 xl:block xl:self-start">
            <p class="mb-1.5 text-xs font-medium text-muted-foreground">Sur cette page</p>
            <ul class="space-y-1 border-l">
                <li v-for="heading in page.headings" :key="heading.id">
                    <a
                        :href="`#${heading.id}`"
                        class="-ml-px block border-l border-transparent py-0.5 pl-3 text-sm text-muted-foreground hover:border-foreground hover:text-foreground"
                        >{{ heading.text }}</a
                    >
                </li>
            </ul>
        </aside>
    </div>
</template>

<style scoped>
.documentation {
    font-size: 0.9375rem;
    line-height: 1.7;
}

.documentation :deep(:where(p, ul, ol, pre, table, blockquote)) {
    margin-block: 0.875rem;
}

.documentation :deep(h2) {
    margin-top: 2.25rem;
    margin-bottom: 0.75rem;
    padding-bottom: 0.375rem;
    border-bottom: 1px solid var(--border);
    font-size: 1.25rem;
    font-weight: 600;
    letter-spacing: -0.01em;
    scroll-margin-top: 1.5rem;
}

.documentation :deep(h3) {
    margin-top: 1.75rem;
    margin-bottom: 0.5rem;
    font-size: 1.0625rem;
    font-weight: 600;
    scroll-margin-top: 1.5rem;
}

.documentation :deep(:where(ul, ol)) {
    padding-left: 1.25rem;
}

.documentation :deep(ul) {
    list-style: disc;
}

.documentation :deep(ol) {
    list-style: decimal;
}

.documentation :deep(li + li) {
    margin-top: 0.25rem;
}

.documentation :deep(li::marker) {
    color: var(--muted-foreground);
}

.documentation :deep(a) {
    color: var(--primary);
    text-decoration: underline;
    text-underline-offset: 3px;
}

.documentation :deep(strong) {
    font-weight: 600;
}

.documentation :deep(:not(pre) > code) {
    border-radius: 0.25rem;
    background: var(--muted);
    padding: 0.0625rem 0.3125rem;
    font-size: 0.8125rem;
}

.documentation :deep(pre) {
    overflow-x: auto;
    border: 1px solid var(--border);
    border-radius: 0.5rem;
    background: var(--muted);
    padding: 0.875rem 1rem;
    font-size: 0.8125rem;
    line-height: 1.6;
}

.documentation :deep(code) {
    font-family: var(--font-mono);
}

.documentation {
    --hl-comment: var(--muted-foreground);
    --hl-string: oklch(0.5 0.13 150);
    --hl-keyword: oklch(0.5 0.19 300);
    --hl-constant: oklch(0.55 0.15 55);
    --hl-variable: oklch(0.5 0.15 255);
    --hl-function: oklch(0.5 0.1 200);
}

:global(.dark) .documentation {
    --hl-string: oklch(0.8 0.13 150);
    --hl-keyword: oklch(0.78 0.13 300);
    --hl-constant: oklch(0.8 0.12 65);
    --hl-variable: oklch(0.78 0.11 250);
    --hl-function: oklch(0.8 0.1 200);
}

.documentation :deep(.hl-comment) {
    color: var(--hl-comment);
    font-style: italic;
}

.documentation :deep(:is(.hl-string, .hl-heredoc)) {
    color: var(--hl-string);
}

.documentation :deep(:is(.hl-keyword, .hl-storage)) {
    color: var(--hl-keyword);
}

.documentation :deep(:is(.hl-constant, .hl-support.hl-type)) {
    color: var(--hl-constant);
}

.documentation :deep(:is(.hl-variable, .hl-entity.hl-other.hl-attribute-name)) {
    color: var(--hl-variable);
}

.documentation :deep(:is(.hl-entity.hl-name, .hl-support.hl-function)) {
    color: var(--hl-function);
}

.documentation :deep(table) {
    display: block;
    overflow-x: auto;
    border-collapse: collapse;
    font-size: 0.875rem;
}

.documentation :deep(:where(th, td)) {
    border-bottom: 1px solid var(--border);
    padding: 0.5rem 0.75rem;
    text-align: left;
    vertical-align: top;
}

.documentation :deep(th) {
    font-weight: 500;
    color: var(--muted-foreground);
}

.documentation :deep(blockquote) {
    border-left: 2px solid var(--border);
    padding-left: 1rem;
    color: var(--muted-foreground);
}
</style>
