import { computed, ref, type Ref } from 'vue'

/** The text of a field while someone types. Without typing, it follows the setting. */
export function useDraft(current: () => string): {
  text: Ref<string>
  /** The typed text, or null when it is what the setting already has. */
  typed: () => string | null
  discard: () => void
} {
  const draft = ref<string | null>(null)
  const text = computed({ get: () => draft.value ?? current(), set: (value) => (draft.value = String(value)) })
  return {
    text,
    typed: () => (draft.value === null || draft.value === current() ? null : draft.value),
    discard: () => (draft.value = null),
  }
}
