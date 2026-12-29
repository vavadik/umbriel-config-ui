<script setup lang="ts">
import { Button } from '@/components/ui/button'
import type { Setting } from '@/lib/sections'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ValueControl from './ValueControl.vue'

type Table = Record<string, unknown>

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown]; toml: [text: string] }>()
const { t } = useI18n()

const table = computed(() => (typeof props.value === 'object' && props.value !== null ? (props.value as Table) : null))
const keyOf = (field: Setting) => field.path.at(-1)!
/** The field that a plain value stands for. Without one, the plain value stands for every field. */
const main = computed(() => props.setting.fields.find((field) => keyOf(field) === 'action') ?? null)
const options = computed(() => props.setting.fields.filter((field) => field !== main.value))
const plain = computed(() => (table.value ? (main.value ? (table.value.action ?? null) : null) : (props.value ?? null)))

/** The latest plain value. A table that came from the file stays a table. */
const wasPlain = ref(table.value === null)
const lastPlain = ref<unknown>(plain.value)
watch([table, plain], () => {
  if (!table.value) wasPlain.value = true
  if (!table.value || main.value) lastPlain.value = plain.value
})

const isOpen = ref(table.value !== null)
const mainSetting = computed<Setting>(() => {
  const isNumber = props.setting.option.type.startsWith('float')
  if (main.value) return { ...main.value, description: props.setting.description }
  const option = { ...props.setting.option, type: isNumber ? 'float' : 'string' }
  return { ...props.setting, option, control: isNumber ? 'number' : 'text' }
})

function valueOf(field: Setting): unknown {
  if (table.value) return table.value[keyOf(field)] ?? field.option.default
  return main.value ? field.option.default : (props.value ?? null)
}

function changeMain(value: unknown) {
  if (!table.value || !main.value) return emit('change', value)
  const next: Table = { ...table.value, action: value }
  if (value === null) delete next.action
  emit('change', Object.keys(next).length ? next : null)
}

function changeOption(field: Setting, value: unknown) {
  const next: Table = { ...(table.value ?? asTable()) }
  const isUnset = value === null || value === field.option.default
  if (!isUnset) next[keyOf(field)] = value
  else if (!main.value && wasPlain.value && lastPlain.value !== null) next[keyOf(field)] = lastPlain.value
  else delete next[keyOf(field)]
  emit('change', simplified(next))
}

function asTable(): Table {
  if (props.value === null || props.value === undefined) return {}
  const fields = main.value ? [main.value] : options.value
  return Object.fromEntries(fields.map((field) => [keyOf(field), props.value]))
}

/** Plain again when nothing but the plain value is left. */
function simplified(next: Table): unknown {
  const keys = Object.keys(next)
  if (keys.length === 0) return null
  if (!wasPlain.value) return next
  if (main.value) return keys.length === 1 && keys[0] === 'action' ? next.action : next
  const isSame = keys.length === options.value.length && keys.every((key) => next[key] === lastPlain.value)
  return isSame ? lastPlain.value : next
}
</script>

<template>
  <div class="flex flex-col items-end gap-2">
    <ValueControl
      :setting="mainSetting"
      :value="plain"
      :disabled="disabled"
      @change="changeMain"
      @toml="(text) => emit('toml', text)"
    />
    <Button size="xs" variant="ghost" :aria-expanded="isOpen" @click="isOpen = !isOpen">
      {{ t(isOpen ? 'control.form.less' : 'control.form.more') }}
    </Button>
    <div v-if="isOpen" class="flex w-full flex-col gap-2 border-l pl-3">
      <div v-for="field in options" :key="keyOf(field)" class="flex items-center justify-between gap-4">
        <span :title="field.description.description ?? undefined">{{ field.description.label }}</span>
        <ValueControl
          :setting="field"
          :value="valueOf(field)"
          :disabled="disabled"
          @change="(value) => changeOption(field, value)"
        />
      </div>
    </div>
  </div>
</template>
