<script setup lang="ts">
import { ref } from 'vue';

defineProps<{ ip: string }>();

const revealed = ref(false);
</script>

<template>
    <span v-if="revealed" class="font-mono whitespace-nowrap select-all">{{ ip }}</span>
    <button
        v-else
        type="button"
        class="cursor-pointer rounded-sm font-mono whitespace-nowrap blur-sm select-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
        title="Afficher l'adresse IP"
        aria-label="Afficher l'adresse IP"
        @click="revealed = true"
    >
        <span aria-hidden="true">{{ ip }}</span>
    </button>
</template>
