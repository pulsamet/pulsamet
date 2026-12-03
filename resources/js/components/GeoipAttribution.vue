<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import type { SharedProps } from '@/types';

const page = usePage<SharedProps>();
</script>

<template>
    <p v-if="page.props.geoipAttribution" class="text-xs text-muted-foreground">
        Pays déterminés à partir de l'adresse IP avec la base
        <a
            href="https://db-ip.com"
            class="underline underline-offset-2 hover:text-foreground"
            target="_blank"
            rel="noopener noreferrer"
            >DB-IP</a
        >.
    </p>
</template>
