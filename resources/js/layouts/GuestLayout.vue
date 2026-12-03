<script setup lang="ts">
import AppLogo from '@/components/AppLogo.vue';
import StatusAlert from '@/components/StatusAlert.vue';
import { Card, CardContent } from '@/components/ui/card';
</script>

<template>
    <div class="flex min-h-screen flex-col items-center justify-center px-4 py-12">
        <div class="w-full max-w-md space-y-6">
            <p class="flex justify-center"><AppLogo /></p>

            <StatusAlert />

            <Card>
                <CardContent class="sm:px-8 sm:py-4">
                    <slot />
                </CardContent>
            </Card>
        </div>
    </div>
</template>
