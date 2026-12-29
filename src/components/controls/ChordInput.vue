<script setup lang="ts">
import RecordDialog from '@/components/keybinds/RecordDialog.vue'
import EntryMenu from '@/components/lists/EntryMenu.vue'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { BUTTONS, parseChord, WHEELS, writeChord } from '@/lib/chord'
import { useDraft } from '@/lib/draft'
import { useConfigStore } from '@/stores/config'
import { Keyboard, Mouse } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

/** A shortcut to type, record or make of a mouse button. */
const props = defineProps<{ label: string; value: string; disabled?: boolean; hasMouse?: boolean; canBeEmpty?: boolean }>()
const emit = defineEmits<{ change: [chord: string] }>()
const { t } = useI18n()
const config = useConfigStore()

const { text, typed, discard } = useDraft(() => props.value)
const problem = ref(false)
const isRecording = ref(false)

function commit() {
  const chord = typed()?.trim()
  if (chord === undefined) return discard()
  problem.value = chord ? !parseChord(chord) : !props.canBeEmpty
  if (problem.value) return
  discard()
  emit('change', chord)
}

function undo() {
  problem.value = false
  discard()
}

function use(chord: string) {
  undo()
  if (chord !== props.value) emit('change', chord)
}

/** Only keys can be recorded, so the keybind stays in its submap. */
function record(text: string) {
  const chord = parseChord(text)!
  const submap = chord.submap || (parseChord(props.value)?.submap ?? '')
  use(writeChord({ ...chord, submap }, config.modKey))
}

/** Umbriel wants a modifier with these, or no app could be clicked any more. */
const pointer = computed(() =>
  [...BUTTONS, ...WHEELS].map((key) => ({
    label: t(`chord.pointer.${key}`),
    run: () => {
      const { submap = '', modifiers = [] } = parseChord(text.value.trim()) ?? {}
      use(writeChord({ submap, modifiers: modifiers.length ? modifiers : ['Mod'], key }, config.modKey))
    },
  })),
)
</script>

<template>
  <div class="flex flex-col items-end gap-1">
    <div class="flex items-center gap-2">
      <Input
        v-model="text"
        :disabled="disabled"
        :aria-label="label"
        :aria-invalid="problem || undefined"
        :placeholder="t('recording.example')"
        spellcheck="false"
        class="w-56 font-mono disabled:cursor-default disabled:opacity-100"
        @input="problem = false"
        @keydown.enter="commit"
        @keydown.esc="undo"
        @blur="commit"
      />
      <template v-if="!disabled">
        <Button size="sm" variant="outline" @click="isRecording = true">
          <Keyboard aria-hidden="true" />{{ t('chord.record') }}
        </Button>
        <EntryMenu v-if="hasMouse" :label="t('chord.mouse')" :items="pointer" :icon="Mouse" />
      </template>
    </div>
    <p v-if="problem" role="alert" class="text-destructive">{{ t('chord.invalid') }}</p>
    <RecordDialog v-model:open="isRecording" :mod-key="config.modKey" @record="record" />
  </div>
</template>
