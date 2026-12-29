import type { Action } from '@/bindings/Action'
import type { EntryRef } from '@/bindings/EntryRef'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { entryChanges } from '@/lib/entries'
import type { Failure } from '@/lib/ipc'
import { removeIn, setIn } from '@/lib/json'
import type { EntryList, Setting } from '@/lib/sections'
import { isSamePath } from '@/lib/schema-path'
import { defineStore } from 'pinia'
import { parse } from 'smol-toml'
import { shallowRef } from 'vue'
import { useConfigStore } from './config'

/** An entry that isn't in any file yet. */
export interface Draft {
  id: number
  list: string[]
  schemaPath: string
  value: JsonValue
  /** The entry it goes below. */
  after: EntryRef | null
  failure: Failure | null
  isSaving: boolean
}

export const useDraftsStore = defineStore('drafts', () => {
  const config = useConfigStore()
  const drafts = shallowRef<Draft[]>([])
  let count = 0

  function add({ list, schemaPath }: Pick<EntryList, 'list' | 'schemaPath'>, value: JsonValue = {}, after: EntryRef | null = null) {
    const id = ++count
    drafts.value = [...drafts.value, { id, list, schemaPath, value, after, failure: null, isSaving: false }]
    return id
  }

  const of = (list: string[]) => drafts.value.filter((draft) => isSamePath(draft.list, list))

  function update(id: number, change: Partial<Draft>) {
    drafts.value = drafts.value.map((draft) => (draft.id === id ? { ...draft, ...change } : draft))
  }

  function change(setting: Setting, action: Action) {
    const draft = drafts.value.find((draft) => draft.id === setting.draft)
    if (!draft) return
    try {
      const value = entryChanges(setting, action).reduce(apply, draft.value)
      update(draft.id, { value, failure: null })
    } catch (reason) {
      const detail = (reason as Error).message
      update(draft.id, { failure: { code: 'save_bad_value', params: { path: setting.field.join('.'), detail } } })
    }
  }

  function cancel(id: number) {
    drafts.value = drafts.value.filter((draft) => draft.id !== id)
  }

  /** False when it was refused; the draft then says why. */
  async function save(id: number): Promise<boolean> {
    const draft = drafts.value.find((draft) => draft.id === id)
    if (!draft || draft.isSaving) return false
    update(id, { failure: null, isSaving: true })
    const { list, value, after } = draft
    const failure = await config.saveList({ kind: 'add', list, value, after })
    if (failure) update(id, { failure, isSaving: false })
    else cancel(id)
    return !failure
  }

  return { drafts, of, add, change, cancel, save }
})

function apply(value: JsonValue, { path, action }: { path: string[]; action: Action }): JsonValue {
  if (action.kind === 'reset') return removeIn(value, path)
  return setIn(value, path, action.kind === 'set' ? action.value : (parse(`x = ${action.value}`).x as JsonValue))
}
