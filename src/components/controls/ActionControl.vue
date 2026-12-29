<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useDraft } from '@/lib/draft'
import { ipc } from '@/lib/ipc'
import type { Setting } from '@/lib/sections'
import { needsArguments, useActionsStore } from '@/stores/actions'
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import PickControl from './PickControl.vue'
import TextControl from './TextControl.vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()
const store = useActionsStore()
onMounted(store.load)

const whole = computed(() => (props.value as string | null) ?? '')
/** Chosen, but still without the arguments it needs. */
const chosen = ref<string | null>(null)
watch(whole, () => (chosen.value = null))

/** A command keeps every space after the first. */
const parts = computed(() => {
  const [, name = '', rest = ''] = /^(\S*)\s?([^]*)$/.exec(whole.value) ?? []
  return chosen.value === null ? { name, rest } : { name: chosen.value, rest: '' }
})
const action = computed(() => store.find(parts.value.name))
const takesArguments = computed(() => parts.value.rest !== '' || (action.value ? !!action.value.arguments : !!parts.value.name))

const items = computed(() => [
  { id: '', label: t('setting.notSet') },
  ...store.actions.map(({ name, description, group }) => ({ id: name, label: name, help: description, group })),
])

const { text, typed, discard } = useDraft(() => parts.value.rest)
const field = useTemplateRef<{ $el: HTMLInputElement }>('field')

async function pick(typedText: string) {
  discard()
  chosen.value = null
  const info = store.find(typedText)
  if (!info || !needsArguments(info)) {
    if (typedText !== whole.value) emit('change', typedText || null)
    return
  }
  if (typedText === parts.value.name) return
  chosen.value = typedText
  await nextTick()
  // The menu gives the focus back to its button first.
  setTimeout(() => field.value?.$el.focus())
}

function commit() {
  isTyping.value = false
  const value = typed()
  discard()
  if (value === null) return
  const { name } = parts.value
  if (value.trim()) emit('change', `${name} ${value}`)
  else if (!action.value || !needsArguments(action.value)) emit('change', name)
}

const isTyping = ref(false)
const suggested = ref<string[]>([])
/** Everything before the word being typed. */
const before = computed(() => /^[^]*\s|^/.exec(text.value)![0])
const suggestions = computed(() => {
  const word = text.value.slice(before.value.length)
  return isTyping.value ? suggested.value.filter((other) => other.startsWith(word) && other !== word) : []
})

watch([isTyping, before, () => parts.value.name], async ([isOn, start, name]) => {
  suggested.value = []
  if (!isOn) return
  const words = await ipc.suggestArguments([name, ...start.split(/\s+/).filter(Boolean), '']).catch(() => [])
  if (start === before.value && name === parts.value.name) suggested.value = words
})

function useSuggestion(word: string) {
  text.value = before.value + word
  commit()
}
</script>

<template>
  <TextControl
    v-if="!store.actions.length"
    :setting="setting"
    :value="value"
    :disabled="disabled"
    @change="(value) => emit('change', value)"
  />
  <div v-else class="flex w-72 flex-col gap-1.5">
    <PickControl
      :label="setting.description.label"
      :value="parts.name"
      :items="items"
      :disabled="disabled"
      class="w-full"
      @pick="pick"
    />
    <Input
      v-if="takesArguments"
      ref="field"
      v-model="text"
      :disabled="disabled"
      :aria-label="t('control.action.arguments', { setting: setting.description.label })"
      :placeholder="action?.arguments"
      :title="text || undefined"
      spellcheck="false"
      class="font-mono disabled:cursor-default disabled:opacity-100"
      @focus="isTyping = true"
      @keydown.enter="commit"
      @keydown.esc="discard"
      @blur="commit"
    />
    <!-- Pressing one must not take the focus, because that would save the unfinished text. -->
    <div v-if="suggestions.length" role="group" :aria-label="t('control.action.suggestions')" class="flex flex-wrap gap-1" @mousedown.prevent>
      <Button v-for="word in suggestions.slice(0, 12)" :key="word" size="xs" variant="outline" @click="useSuggestion(word)">
        {{ word }}
      </Button>
    </div>
    <p v-if="action" class="text-muted-foreground text-xs">{{ action.description }}</p>
  </div>
</template>
