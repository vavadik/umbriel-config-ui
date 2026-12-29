<script setup lang="ts">
import { Input } from '@/components/ui/input'
import type { Setting } from '@/lib/sections'

defineProps<{ setting: Setting; disabled: boolean }>()
</script>

<template>
  <Input
    :model-value="setting.value as string"
    :disabled="disabled"
    :aria-label="setting.description.label"
    :title="setting.value as string"
    class="w-72 disabled:cursor-default disabled:opacity-100"
  />
</template>
