<script setup lang="ts">
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';

defineProps<{ label: string; id: string; error?: string; hint?: string }>();
</script>

<template>
    <Field :data-invalid="error ? true : undefined">
        <FieldLabel :for="id">{{ label }}</FieldLabel>
        <slot />
        <FieldDescription v-if="hint">{{ hint }}</FieldDescription>
        <FieldError v-if="error">{{ error }}</FieldError>
    </Field>
</template>
