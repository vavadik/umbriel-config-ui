<script setup lang="ts">
import { Input } from '@/components/ui/input'
import type { Setting } from '@/lib/sections'

defineProps<{ setting: Setting; disabled: boolean }>()
</script>

<template>
  <div class="flex items-center gap-2.5">
    <span
      aria-hidden="true"
      class="size-7 rounded-md border"
      :style="{ backgroundColor: setting.value as string }"
    />
    <Input
      :model-value="setting.value as string"
      :disabled="disabled"
      :aria-label="setting.description.label"
      class="w-28 disabled:cursor-default disabled:opacity-100"
    />
  </div>
</template>
