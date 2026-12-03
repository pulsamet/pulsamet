<script setup lang="ts">
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Textarea } from '@/components/ui/textarea';

withDefaults(
    defineProps<{
        label: string;
        name: string;
        type?: 'text' | 'email' | 'password' | 'textarea' | 'select';
        error?: string;
        hint?: string;
        defaultValue?: string;
        autocomplete?: string;
        required?: boolean;
        readonly?: boolean;
        rows?: number;
        options?: string[];
    }>(),
    {
        type: 'text',
        error: undefined,
        hint: undefined,
        defaultValue: '',
        autocomplete: undefined,
        required: false,
        readonly: false,
        rows: 4,
        options: () => [],
    },
);
</script>

<template>
    <Field :data-invalid="error ? true : undefined">
        <FieldLabel :for="name">{{ label }}</FieldLabel>

        <Textarea
            v-if="type === 'textarea'"
            :id="name"
            :name="name"
            :rows="rows"
            :readonly="readonly"
            :aria-invalid="error ? true : undefined"
            class="font-mono read-only:text-muted-foreground"
            :default-value="defaultValue"
        />
        <NativeSelect
            v-else-if="type === 'select'"
            :id="name"
            :name="name"
            class="w-full"
            :aria-invalid="error ? true : undefined"
            :model-value="defaultValue"
        >
            <NativeSelectOption v-for="option in options" :key="option" :value="option">
                {{ option }}
            </NativeSelectOption>
        </NativeSelect>
        <Input
            v-else
            :id="name"
            :name="name"
            :type="type"
            :autocomplete="autocomplete"
            :required="required"
            :readonly="readonly"
            :aria-invalid="error ? true : undefined"
            class="read-only:text-muted-foreground"
            :default-value="defaultValue"
        />

        <FieldDescription v-if="hint">{{ hint }}</FieldDescription>
        <FieldError v-if="error">{{ error }}</FieldError>
    </Field>
</template>
