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
    <div class="flex min-h-screen flex-col items-center justify-center gap-6 bg-background px-6 text-foreground">
        <main class="flex items-center gap-4">
            <span class="border-r border-border pr-4 text-lg font-medium text-primary">
                {{ error.status }}
            </span>
            <p class="text-sm text-muted-foreground">{{ error.message }}</p>
        </main>
        <Button as-child variant="outline">
            <Link href="/">Retour à l'accueil</Link>
        </Button>
    </div>
</template>
