<script setup lang="ts">
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { UNSET } from '@/lib/editable'
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const current = computed(() => (props.value as string | null) ?? UNSET)
/** Includes a value the schema doesn't list, so it never disappears. */
const options = computed(() => {
  const { values, default: standard } = props.setting.option
  return [...new Set([...(standard === null ? [UNSET] : []), ...(values ?? []), current.value])]
})

const label = (option: string) => (option === UNSET ? t('setting.notSet') : option)
</script>

<template>
  <Select
    :model-value="current"
    :disabled="disabled"
    @update:model-value="(option) => emit('change', option === UNSET ? null : option)"
  >
    <SelectTrigger
      :aria-label="setting.description.label"
      class="min-w-36 disabled:cursor-default disabled:opacity-100"
    >
      <SelectValue>{{ label(current) }}</SelectValue>
    </SelectTrigger>
    <SelectContent>
      <SelectItem v-for="option in options" :key="option" :value="option">{{ label(option) }}</SelectItem>
    </SelectContent>
  </Select>
</template>
