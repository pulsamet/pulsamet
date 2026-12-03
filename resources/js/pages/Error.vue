<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Link } from '@inertiajs/vue3';

defineProps<{
    error: {
        status: number;
        message: string;
    };
}>();
</script>

<template>
    <main
        class="flex min-h-screen flex-col items-center justify-center gap-6 bg-background px-6 text-center text-foreground"
    >
        <p class="text-6xl font-semibold tracking-tight text-primary tabular-nums">{{ error.status }}</p>
        <p class="max-w-sm text-muted-foreground">{{ error.message }}</p>
        <Button as-child variant="outline">
            <Link href="/">Retour à l'accueil</Link>
        </Button>
    </main>
</template>
