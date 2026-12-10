<script setup lang="ts">
import { CircleHelp } from '@lucide/vue';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';

defineProps<{ label: string }>();
</script>

<template>
    <TooltipProvider>
        <Tooltip>
            <TooltipTrigger as-child>
                <button
                    type="button"
                    :aria-label="label"
                    class="rounded-full text-muted-foreground hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/40 focus-visible:outline-none"
                >
                    <CircleHelp class="size-3.5" aria-hidden="true" />
                </button>
            </TooltipTrigger>
            <TooltipContent side="bottom" class="block max-w-sm space-y-2 text-left">
                <slot />
            </TooltipContent>
        </Tooltip>
    </TooltipProvider>
</template>
