<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { useDraft } from '@/lib/draft'
import { ref } from 'vue'

const props = defineProps<{
  text: string
  label: string
  disabled?: boolean
  numeric?: boolean
  /** What is wrong with a text, or null. */
  check: (text: string) => string | null
}>()
/** An empty text removes the entry. `enter` says that the user goes on typing. */
const emit = defineEmits<{ commit: [text: string, enter: boolean]; cancel: [] }>()

const { text: shown, typed, discard } = useDraft(() => props.text)
const error = ref<string | null>(null)

function commit(enter: boolean) {
  const text = (typed() ?? props.text).trim()
  error.value = text === '' ? null : props.check(text)
  if (error.value) return
  discard()
  if (text !== props.text || text === '') emit('commit', text, enter)
}

function cancel() {
  discard()
  error.value = null
  emit('cancel')
}
</script>

<template>
  <div class="min-w-0 flex-1">
    <Input
      v-model="shown"
      :disabled="disabled"
      :aria-label="label"
      :aria-invalid="!!error || undefined"
      :title="shown || undefined"
      :inputmode="numeric ? 'decimal' : undefined"
      class="disabled:cursor-default disabled:opacity-100"
      @keydown.enter="commit(true)"
      @keydown.esc="cancel"
      @blur="commit(false)"
    />
    <p v-if="error" role="alert">{{ error }}</p>
  </div>
</template>
