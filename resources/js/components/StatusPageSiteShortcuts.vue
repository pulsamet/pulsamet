<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Link } from '@inertiajs/vue3';
import { ref } from 'vue';

const props = defineProps<{ sites: { id: number; name: string }[] }>();

const selected = ref(props.sites[0]?.id);
</script>

<template>
    <template v-if="sites.length <= 3">
        <Button v-for="site in sites" :key="site.id" variant="outline" as-child>
            <Link :href="`/status-pages/create?site=${site.id}`">Créer pour {{ site.name }}</Link>
        </Button>
    </template>
    <div v-else class="flex items-center gap-2">
        <NativeSelect v-model="selected" aria-label="Site de la page de statut">
            <NativeSelectOption v-for="site in sites" :key="site.id" :value="site.id">
                {{ site.name }}
            </NativeSelectOption>
        </NativeSelect>
        <Button variant="outline" as-child>
            <Link :href="`/status-pages/create?site=${selected}`">Créer pour ce site</Link>
        </Button>
    </div>
</template>
