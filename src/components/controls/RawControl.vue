<script setup lang="ts">
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const { t } = useI18n()

const lines = computed(() => {
  const value = props.value
  if (Array.isArray(value)) return [value.length ? value.map(inline).join(', ') : t('setting.emptyList')]
  if (value !== null && typeof value === 'object') {
    return Object.entries(value).map(([key, item]) => `${key} = ${inline(item)}`)
  }
  return [inline(value)]
})

function inline(value: unknown): string {
  return typeof value === 'string' ? value : JSON.stringify(value)
}
</script>

<template>
  <div
    role="group"
    :aria-label="setting.description.label"
    class="bg-muted max-w-96 rounded-md px-2.5 py-1.5 font-mono text-xs wrap-anywhere"
  >
    <div v-for="(line, index) in lines" :key="index">{{ line }}</div>
  </div>
</template>
