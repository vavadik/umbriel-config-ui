<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import ChordInput from '@/components/controls/ChordInput.vue'
import ValueControl from '@/components/controls/ValueControl.vue'
import { Button } from '@/components/ui/button'
import { isLoneModifier, isWheel, parseChord } from '@/lib/chord'
import { isComplete, tableOf, takenBy, withField, type Keybind } from '@/lib/keybinds'
import { entryFields, type Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import KeybindSummary from './KeybindSummary.vue'

const props = defineProps<{
  chord: string
  value: JsonValue
  keybinds: Keybind[]
  disabled: boolean
  isDraft?: boolean
}>()
const emit = defineEmits<{ chord: [chord: string]; value: [value: JsonValue]; show: [chord: string] }>()
const { t } = useI18n()
const config = useConfigStore()

const fields = computed(() => {
  if (!config.state) return []
  const list = { list: ['keybinds'], schemaPath: 'keybinds.<name>' }
  const [setting] = entryFields(config.state, config.locale, list, { value: props.value, index: props.chord })
  const parsed = parseChord(props.chord)
  // Umbriel can't tell when a wheel is released, and a modifier alone already waits for it.
  const hasRelease = !parsed || !(isWheel(parsed) || isLoneModifier(parsed))
  const table = tableOf(props.value)
  const order = ['action', 'release']
  return (setting?.fields ?? [])
    .map((field) => ({ field, key: field.path.at(-1)!, value: table[field.path.at(-1)!] ?? field.option.default }))
    .filter(({ key, value }) => key !== 'release' || hasRelease || value !== null)
    .sort((a, b) => (order.indexOf(a.key) + 1 || 3) - (order.indexOf(b.key) + 1 || 3))
})

/** Keys that were refused because something else has them. */
const refused = ref<string | null>(null)
const taken = computed(() => {
  const chord = props.isDraft ? props.chord : refused.value
  return chord ? takenBy(props.keybinds, chord, config.modKey, props.isDraft ? undefined : props.chord) : undefined
})

function changeChord(chord: string) {
  refused.value = chord
  if (props.isDraft || !taken.value) emit('chord', chord)
}

const isLacking = ref(false)

function change(field: Setting, key: string, value: unknown) {
  const next = withField(props.value, key, value as JsonValue, field.option.default)
  isLacking.value = !props.isDraft && !isComplete(next)
  if (!isLacking.value) emit('value', next)
}
</script>

<template>
  <div class="flex flex-col">
    <div class="flex items-center gap-5 py-2 max-[760px]:flex-wrap">
      <span class="flex-1 font-semibold">{{ t('keybinds.keys') }}</span>
      <ChordInput :label="t('keybinds.keys')" :value="chord" :disabled="disabled" has-mouse @change="changeChord" />
    </div>
    <div v-if="taken" role="alert" class="text-destructive flex flex-wrap items-center justify-end gap-x-2 pb-2">
      <span>{{ t('keybinds.taken') }}</span>
      <KeybindSummary :value="taken.value" />
      <Button size="xs" variant="outline" @click="emit('show', taken.chord)">{{ t('keybinds.show') }}</Button>
    </div>
    <div v-for="{ field, key, value: current } in fields" :key="key" class="flex items-center gap-5 py-2 max-[760px]:flex-wrap">
      <div class="min-w-0 flex-1">
        <span class="font-semibold">{{ field.description.label }}</span>
        <div v-if="field.description.description" class="text-muted-foreground">{{ field.description.description }}</div>
      </div>
      <ValueControl
        :setting="field"
        :value="current"
        :disabled="disabled"
        class="shrink-0"
        @change="(next) => change(field, key, next)"
      />
    </div>
    <p v-if="isLacking" role="alert" class="text-destructive">{{ t('keybinds.lacking') }}</p>
  </div>
</template>
