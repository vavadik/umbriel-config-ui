<script setup lang="ts">
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import type { Setting } from '@/lib/sections'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ListControl from './ListControl.vue'
import NumberControl from './NumberControl.vue'
import TextControl from './TextControl.vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const words = computed(() => props.setting.option.values ?? [])
const isList = computed(() => props.setting.option.type.endsWith('_array'))
const kinds = computed(() => [...words.value, 'number', isList.value ? 'list' : 'text'])

function kindOf(value: unknown): string {
  if (typeof value === 'string' && words.value.includes(value)) return value
  if (Array.isArray(value) || (typeof value === 'string' && isList.value)) return 'list'
  return typeof value === 'string' ? 'text' : 'number'
}

/** Chosen in the menu, but without a value yet. */
const picked = ref<string | null>(null)
watch(() => props.value, () => (picked.value = null))
const kind = computed(() => picked.value ?? kindOf(props.value))
const value = computed(() => (picked.value === null ? (props.value ?? null) : null))

const labels: Record<string, () => string> = {
  number: () => t(isList.value ? 'control.kind.count' : 'control.kind.position'),
  text: () => t('control.kind.name'),
  list: () => t('control.kind.names'),
}
const label = (kind: string) => (words.value.includes(kind) ? kind : labels[kind]!())

function pick(next: string) {
  if (words.value.includes(next)) return emit('change', next)
  picked.value = next === kindOf(props.value) ? null : next
}

/** What the chosen kind needs from a control of its own. */
const part = computed<Setting>(() => {
  const type = { number: 'int', text: 'string', list: 'string_array' }[kind.value] ?? 'string'
  return { ...props.setting, option: { ...props.setting.option, type, values: null, default: null } }
})
</script>

<template>
  <div class="flex items-start justify-end gap-2">
    <component
      :is="{ number: NumberControl, text: TextControl, list: ListControl }[kind]"
      v-if="!words.includes(kind)"
      :key="kind"
      :setting="part"
      :value="value"
      :disabled="disabled"
      plain
      @change="(value: unknown) => emit('change', value)"
    />
    <Select :model-value="kind" :disabled="disabled" @update:model-value="(kind) => pick(kind as string)">
      <SelectTrigger
        :aria-label="t('control.kind.label', { setting: setting.description.label })"
        class="min-w-28 disabled:cursor-default disabled:opacity-100"
      >
        <SelectValue>{{ label(kind) }}</SelectValue>
      </SelectTrigger>
      <SelectContent>
        <SelectItem v-for="option in kinds" :key="option" :value="option">{{ label(option) }}</SelectItem>
      </SelectContent>
    </Select>
  </div>
</template>
