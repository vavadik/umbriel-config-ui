import type { Preview } from '@/bindings/Preview'
import type { Labels } from '@/stores/config'
import { useConfigStore } from '@/stores/config'
import { computed, reactive, ref, shallowRef } from 'vue'
import { toFailure, type Failure } from './ipc'

/** What a set of new files would change: asks for it, and writes it once the user has seen it. */
export function useChanges(ask: () => Promise<Preview>, kind: () => Exclude<Labels, string[] | 'undo'>, done: () => void) {
  const config = useConfigStore()
  const preview = shallowRef<Preview | null>(null)
  const failure = shallowRef<Failure | null>(null)
  const isApplying = ref(false)
  /** Files that stay as they are don't count. */
  const isNothing = computed(() => !!preview.value && preview.value.files.every((file) => file.kind === 'unused'))
  const canApply = computed(() => !!preview.value && preview.value.errors.length === 0 && !isApplying.value)
  let questions = 0

  /** `reason` says why it is asked again. */
  async function check(reason: Failure | null = null) {
    const question = ++questions
    preview.value = null
    failure.value = reason
    try {
      const answer = await config.ask(ask)
      if (question === questions) preview.value = answer
    } catch (reason) {
      if (question === questions) failure.value = toFailure(reason)
    }
  }

  /** The answer that is still to come doesn't matter any more. */
  function forget() {
    questions++
    preview.value = failure.value = null
  }

  async function apply() {
    isApplying.value = true
    const problem = await config.applyImport(preview.value!.id, kind())
    isApplying.value = false
    if (!problem) done()
    else if (problem.code === 'import_changed') void check(problem)
    else failure.value = problem
  }

  return reactive({ preview, failure, isApplying, isNothing, canApply, check, forget, apply })
}

export type Changes = ReturnType<typeof useChanges>
