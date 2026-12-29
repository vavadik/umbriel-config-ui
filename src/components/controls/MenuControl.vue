<script setup lang="ts">
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'

const props = defineProps<{ setting: Setting; disabled: boolean }>()

const value = computed(() => props.setting.value as string)
/** Includes a value the schema doesn't list, so it never disappears. */
const options = computed(() => [...new Set([...(props.setting.option.values ?? []), value.value])])
</script>

<template>
  <Select :model-value="value" :disabled="disabled">
    <SelectTrigger
      :aria-label="setting.description.label"
      class="min-w-36 disabled:cursor-default disabled:opacity-100"
    >
      <SelectValue>{{ value }}</SelectValue>
    </SelectTrigger>
    <SelectContent>
      <SelectItem v-for="option in options" :key="option" :value="option">{{ option }}</SelectItem>
    </SelectContent>
  </Select>
</template>
