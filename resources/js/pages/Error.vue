<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

defineProps<{
    error: {
        status: number;
        message: string;
    };
}>();
</script>

<template>
    <div class="flex min-h-screen flex-col items-center justify-center gap-6 bg-background px-6 text-foreground">
        <main class="flex items-center gap-4">
            <span class="border-r border-border pr-4 text-lg font-medium text-accent">
                {{ error.status }}
            </span>
            <p class="text-sm text-muted">{{ error.message }}</p>
        </main>
        <Link href="/" class="text-sm text-muted transition hover:text-foreground">Retour à l'accueil</Link>
    </div>
</template>
