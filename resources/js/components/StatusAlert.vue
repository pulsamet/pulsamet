<script setup lang="ts">
import { Alert, AlertDescription } from '@/components/ui/alert';
import type { SharedProps } from '@/types';
import { CircleAlert, CircleCheck } from '@lucide/vue';
import { usePage } from '@inertiajs/vue3';

const page = usePage<SharedProps>();
</script>

<template>
    <Alert v-if="page.props.status" class="border-success/30 text-success" role="status">
        <CircleCheck />
        <AlertDescription class="text-success">{{ page.props.status }}</AlertDescription>
    </Alert>
    <Alert v-if="page.props.error" variant="destructive" role="alert">
        <CircleAlert />
        <AlertDescription>{{ page.props.error }}</AlertDescription>
    </Alert>
</template>
