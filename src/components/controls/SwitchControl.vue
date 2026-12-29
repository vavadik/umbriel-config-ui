<script setup lang="ts">
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { UNSET } from '@/lib/editable'
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

/** "Not set" and "Off" can mean different things, and a switch can't show both. */
const hasThreeStates = computed(() => props.setting.option.default === null)
const choices = computed(() => [
  { key: UNSET, value: null, label: t('setting.notSet') },
  { key: 'on', value: true, label: t('setting.on') },
  { key: 'off', value: false, label: t('setting.off') },
])
const current = computed(() => choices.value.find(({ value }) => value === props.value) ?? choices.value[0]!)
</script>

<template>
  <Select
    v-if="hasThreeStates"
    :model-value="current.key"
    :disabled="disabled"
    @update:model-value="(key) => emit('change', choices.find((choice) => choice.key === key)!.value)"
  >
    <SelectTrigger
      :aria-label="setting.description.label"
      class="min-w-36 disabled:cursor-default disabled:opacity-100"
    >
      <SelectValue>{{ current.label }}</SelectValue>
    </SelectTrigger>
    <SelectContent>
      <SelectItem v-for="choice in choices" :key="choice.key" :value="choice.key">{{ choice.label }}</SelectItem>
    </SelectContent>
  </Select>
  <Switch
    v-else
    :model-value="value as boolean"
    :disabled="disabled"
    :aria-label="setting.description.label"
    class="data-disabled:cursor-default data-disabled:opacity-100"
    @update:model-value="(on) => emit('change', on)"
  />
</template>
