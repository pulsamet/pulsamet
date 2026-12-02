<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';

const props = withDefaults(
    defineProps<{
        variant?: 'primary' | 'secondary' | 'danger';
        type?: 'button' | 'submit';
        href?: string;
        loading?: boolean;
        disabled?: boolean;
    }>(),
    { variant: 'primary', type: 'button', href: undefined, loading: false, disabled: false },
);

const classes = computed(() => [
    'inline-flex items-center justify-center gap-2 rounded-lg px-4 py-2 text-sm font-medium transition',
    'focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-background',
    'disabled:cursor-not-allowed disabled:opacity-50',
    {
        primary: 'bg-accent text-white hover:bg-accent-hover',
        secondary: 'border border-border bg-surface text-foreground hover:border-muted',
        danger: 'bg-danger/10 text-danger ring-1 ring-danger/40 hover:bg-danger/20',
    }[props.variant],
]);
</script>

<template>
    <Link v-if="href" :href="href" :class="classes">
        <slot />
    </Link>
    <button v-else :type="type" :disabled="disabled || loading" :class="classes">
        <slot />
    </button>
</template>
