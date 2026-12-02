<script setup lang="ts">
import { computed } from 'vue';

const props = withDefaults(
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

const controlClasses = computed(() => [
    'block w-full rounded-lg border bg-background px-3 py-2 text-sm text-foreground placeholder:text-muted/60',
    'focus:outline-none focus:ring-2 focus:ring-accent read-only:text-muted',
    props.error ? 'border-danger' : 'border-border',
]);
</script>

<template>
    <div class="space-y-1.5">
        <label :for="name" class="block text-sm font-medium">{{ label }}</label>

        <textarea
            v-if="type === 'textarea'"
            :id="name"
            :name="name"
            :rows="rows"
            :readonly="readonly"
            :class="[controlClasses, 'font-mono']"
            :value="defaultValue"
        />
        <select v-else-if="type === 'select'" :id="name" :name="name" :class="controlClasses">
            <option v-for="option in options" :key="option" :value="option" :selected="option === defaultValue">
                {{ option }}
            </option>
        </select>
        <input
            v-else
            :id="name"
            :name="name"
            :type="type"
            :autocomplete="autocomplete"
            :required="required"
            :readonly="readonly"
            :class="controlClasses"
            :value="defaultValue"
        />

        <p v-if="hint" class="text-xs text-muted">{{ hint }}</p>
        <p v-if="error" class="text-xs text-danger" role="alert">{{ error }}</p>
    </div>
</template>
