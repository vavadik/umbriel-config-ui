<script setup lang="ts">
import MessageBox from '@/components/settings/MessageBox.vue'
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { parseChord, writeChord } from '@/lib/chord'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { useEventListener } from '@vueuse/core'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'

/** Umbriel can be told to keep its keybinds from a window, and then no key arrives. */
const PATIENCE = 10_000

const props = defineProps<{ modKey: string }>()
const emit = defineEmits<{ record: [chord: string] }>()
const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()

const held = ref<string[]>([])
/** Typing instead of recording, because recording didn't work. */
const isTyping = ref(false)
const failure = shallowRef<Failure | null>(null)
const text = ref('')
const typed = computed(() => parseChord(text.value.trim()))
const shown = computed(() => [...held.value.map((name) => (name === props.modKey ? 'Mod' : name)), '…'].join('+'))

/** Changes when a recording starts or ends, so late answers are ignored. */
let run = 0
let isRunning = false
let timer = 0
let listeners: (() => void)[] = []

watch(open, (isOpen) => (isOpen ? void begin() : end()), { immediate: true })
onScopeDispose(end)
// Rust ends it too, but the page may be all that is left of the focus.
useEventListener(window, 'blur', () => !isTyping.value && (open.value = false))

async function begin() {
  const current = ++run
  isRunning = true
  held.value = []
  text.value = ''
  failure.value = null
  isTyping.value = false
  timer = window.setTimeout(giveUp, PATIENCE)
  const added = await Promise.all([ipc.onRecordingStep(onStep), ipc.onRecordingEnded(onEnded)])
  if (current !== run) return added.forEach((remove) => remove())
  listeners = added
  try {
    await ipc.startRecording()
  } catch (reason) {
    if (current !== run) return
    failure.value = toFailure(reason)
    giveUp()
  }
  // It ended while starting.
  if (!isRunning) void stop()
}

function onStep(modifiers: string[]) {
  window.clearTimeout(timer)
  held.value = modifiers
}

function onEnded(chord: string | null) {
  open.value = false
  const parsed = chord && parseChord(chord)
  if (parsed) emit('record', writeChord(parsed, props.modKey))
}

const stop = () => ipc.stopRecording().catch(() => {})

function release() {
  run++
  isRunning = false
  window.clearTimeout(timer)
  listeners.forEach((remove) => remove())
  listeners = []
  void stop()
}

/** While recording, no key would reach the text field. */
function giveUp() {
  release()
  isTyping.value = true
}

function end() {
  if (run > 0) release()
}

function useTyped() {
  if (!typed.value) return
  open.value = false
  emit('record', writeChord(typed.value, props.modKey))
}
</script>

<template>
  <AlertDialog v-model:open="open">
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>{{ t('recording.title') }}</AlertDialogTitle>
        <AlertDialogDescription>
          {{ isTyping && !failure ? t('recording.noKeys') : t('recording.help') }}
        </AlertDialogDescription>
      </AlertDialogHeader>
      <MessageBox v-if="failure" :message="failure" />
      <Input
        v-if="isTyping"
        v-model="text"
        :aria-label="t('recording.text')"
        :placeholder="t('recording.example')"
        spellcheck="false"
        class="font-mono"
        @keydown.enter="useTyped"
      />
      <p v-else role="status" class="py-4 text-center font-mono text-xl">{{ shown }}</p>
      <AlertDialogFooter>
        <AlertDialogCancel>{{ t('list.cancel') }}</AlertDialogCancel>
        <Button v-if="isTyping" :disabled="!typed" @click="useTyped">{{ t('recording.use') }}</Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
