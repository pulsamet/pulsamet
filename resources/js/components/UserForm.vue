<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import type { SiteOption, SiteRole, UserFormValues } from '@/types';
import { Link, useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

type Access = SiteRole | 'none';

const props = defineProps<{
    user: UserFormValues;
    sites: SiteOption[];
    action: string;
    method: 'post' | 'put';
    submitLabel: string;
}>();

const form = useForm({
    name: props.user.name,
    email: props.user.email,
    is_admin: props.user.isAdmin,
    sites: props.user.sites.map((site) => ({ site_id: site.siteId, role: site.role })),
});

const accessBySite = computed(() => new Map(form.sites.map((site) => [site.site_id, site.role])));

function accessOf(siteId: number): Access {
    return accessBySite.value.get(siteId) ?? 'none';
}

function setAccess(siteId: number, access: Access) {
    const others = form.sites.filter((site) => site.site_id !== siteId);

    form.sites = access === 'none' ? others : [...others, { site_id: siteId, role: access }];
}

function siteError(siteId: number): string | undefined {
    const index = form.sites.findIndex((site) => site.site_id === siteId);

    return index === -1 ? undefined : (form.errors[`sites.${index}.site_id`] ?? form.errors[`sites.${index}.role`]);
}

const roleOptions = [
    { value: false, title: 'Membre', description: 'Accès uniquement aux sites choisis ci-dessous' },
    {
        value: true,
        title: 'Administrateur',
        description: 'Accès complet à tous les sites, aux utilisateurs et aux ressources',
    },
];

function submit() {
    form.submit(props.method, props.action);
}
</script>

<template>
    <form class="space-y-6" @submit.prevent="submit">
        <Field :data-invalid="form.errors.name ? true : undefined">
            <FieldLabel for="name">Nom</FieldLabel>
            <Input
                id="name"
                v-model="form.name"
                name="name"
                :aria-invalid="form.errors.name ? true : undefined"
                required
            />
            <FieldError v-if="form.errors.name">{{ form.errors.name }}</FieldError>
        </Field>
        <Field :data-invalid="form.errors.email ? true : undefined">
            <FieldLabel for="email">Adresse e-mail</FieldLabel>
            <Input
                id="email"
                v-model="form.email"
                name="email"
                type="email"
                autocomplete="off"
                :aria-invalid="form.errors.email ? true : undefined"
                required
            />
            <FieldError v-if="form.errors.email">{{ form.errors.email }}</FieldError>
        </Field>

        <fieldset class="space-y-2" :data-invalid="form.errors.is_admin ? true : undefined">
            <legend class="mb-2 text-sm font-medium">Rôle</legend>
            <label
                v-for="option in roleOptions"
                :key="option.title"
                :class="[
                    'flex items-start gap-3 rounded-lg border px-4 py-3 transition-colors',
                    user.isCurrent ? 'cursor-not-allowed opacity-60' : 'cursor-pointer hover:bg-muted/50',
                    form.is_admin === option.value && 'border-primary bg-primary/5',
                ]"
            >
                <input
                    v-model="form.is_admin"
                    type="radio"
                    name="is_admin"
                    :value="option.value"
                    :disabled="user.isCurrent"
                    class="mt-1 accent-primary"
                />
                <span class="space-y-0.5">
                    <span class="block text-sm font-medium">{{ option.title }}</span>
                    <span class="block text-sm text-muted-foreground">{{ option.description }}</span>
                </span>
            </label>
            <p v-if="user.isCurrent" class="text-sm text-muted-foreground">
                Vous ne pouvez pas retirer votre propre rôle d'administrateur.
            </p>
            <FieldError v-if="form.errors.is_admin">{{ form.errors.is_admin }}</FieldError>
        </fieldset>

        <fieldset v-if="!form.is_admin" class="space-y-3">
            <legend class="text-sm font-medium">Accès aux sites</legend>
            <p class="text-sm text-muted-foreground">
                Un lecteur consulte uniquement les statistiques. Un gestionnaire peut aussi modifier les paramètres du
                site.
            </p>
            <p
                v-if="!sites.length"
                class="rounded-lg border border-dashed px-4 py-6 text-center text-sm text-muted-foreground"
            >
                Aucun site n'existe pour le moment.
            </p>
            <ul v-else class="divide-y overflow-hidden rounded-xl border">
                <li v-for="site in sites" :key="site.id" class="px-4 py-3">
                    <Field
                        orientation="horizontal"
                        class="items-center"
                        :data-invalid="siteError(site.id) ? true : undefined"
                    >
                        <div class="min-w-0 flex-1">
                            <FieldLabel :for="`site-${site.id}`" class="block truncate">{{ site.name }}</FieldLabel>
                            <FieldDescription class="truncate">{{ site.domain }}</FieldDescription>
                        </div>
                        <NativeSelect
                            :id="`site-${site.id}`"
                            class="w-44"
                            :model-value="accessOf(site.id)"
                            @update:model-value="setAccess(site.id, $event as Access)"
                        >
                            <NativeSelectOption value="none">Aucun accès</NativeSelectOption>
                            <NativeSelectOption value="viewer">Lecteur</NativeSelectOption>
                            <NativeSelectOption value="manager">Gestionnaire</NativeSelectOption>
                        </NativeSelect>
                    </Field>
                    <FieldError v-if="siteError(site.id)" class="mt-1">{{ siteError(site.id) }}</FieldError>
                </li>
            </ul>
            <FieldError v-if="form.errors.sites">{{ form.errors.sites }}</FieldError>
        </fieldset>

        <div class="flex gap-3 border-t pt-6">
            <Button type="submit" :disabled="form.processing">{{ submitLabel }}</Button>
            <Button as-child variant="ghost">
                <Link href="/users">Retour</Link>
            </Button>
        </div>
    </form>
</template>
