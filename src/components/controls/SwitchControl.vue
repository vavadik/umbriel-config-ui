<script setup lang="ts">
import { Switch } from '@/components/ui/switch'
import type { Setting } from '@/lib/sections'

defineProps<{ setting: Setting; disabled: boolean }>()
</script>

<template>
  <Switch
    :model-value="setting.value as boolean"
    :disabled="disabled"
    :aria-label="setting.description.label"
    class="data-disabled:cursor-default data-disabled:opacity-100"
  />
</template>
