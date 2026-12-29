import type { Action } from '@/bindings/Action'
import type { EntryRef } from '@/bindings/EntryRef'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { appliesToAll, changedValue, entryChanges, kindOf, locate } from '@/lib/entries'
import type { Failure } from '@/lib/ipc'
import type { EntryList, NameList, Setting } from '@/lib/sections'
import { isSamePath } from '@/lib/schema-path'
import { defineStore } from 'pinia'
import { shallowRef, watch } from 'vue'
import { useConfigStore } from './config'

/** An entry that isn't in any file yet. */
export interface Draft {
  id: number
  list: string[]
  schemaPath: string
  value: JsonValue
  /** The names to add it under, below `list`. Null for an entry of a list. */
  names: string[] | null
  /** The entry it goes below. */
  after: EntryRef | null
  failure: Failure | null
  isSaving: boolean
}

export const useDraftsStore = defineStore('drafts', () => {
  const config = useConfigStore()
  const drafts = shallowRef<Draft[]>([])
  let count = 0

  watch(
    () => config.state?.tree?.entries,
    (now, before) => {
      if (!now || !before) return
      drafts.value = drafts.value.map((draft) => ({ ...draft, after: draft.after && locate(draft.after, before, now) }))
    },
    { flush: 'sync' },
  )

  function add({ list, schemaPath }: Pick<EntryList, 'list' | 'schemaPath'>, value: JsonValue = {}, after: EntryRef | null = null) {
    const id = ++count
    drafts.value = [...drafts.value, { id, list, schemaPath, value, names: null, after, failure: null, isSaving: false }]
    return id
  }

  function addNamed({ path, schemaPath }: NameList) {
    const { names = ['name'], value: isValue, start = null } = kindOf(schemaPath) ?? {}
    const value = isValue ? start : {}
    const draft = { id: ++count, list: path, schemaPath, value, names: names.map(() => ''), after: null }
    // Below an app that is already there, only the last name is missing.
    draft.names = draft.names.slice(path.length + names.length - schemaPath.split('.').length)
    drafts.value = [...drafts.value, { ...draft, failure: null, isSaving: false }]
    return draft.id
  }

  const of = (list: string[]) => drafts.value.filter((draft) => !draft.names && isSamePath(draft.list, list))
  const namedOf = ({ path }: NameList) => drafts.value.filter((draft) => draft.names && isSamePath(draft.list, path))

  function setName(id: number, index: number, text: string) {
    const names = drafts.value.find((draft) => draft.id === id)?.names
    if (names) update(id, { names: names.with(index, text), failure: null })
  }

  const setValue = (id: number, value: JsonValue) => update(id, { value, failure: null })

  function update(id: number, change: Partial<Draft>) {
    drafts.value = drafts.value.map((draft) => (draft.id === id ? { ...draft, ...change } : draft))
  }

  function change(setting: Setting, action: Action) {
    const draft = drafts.value.find((draft) => draft.id === setting.draft)
    if (!draft) return
    try {
      update(draft.id, { value: changedValue(draft.value, entryChanges(setting, action)), failure: null })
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
    if (appliesToAll(draft.schemaPath, draft.value) && !(await config.askAboutAll(draft.schemaPath))) return false
    update(id, { failure: null, isSaving: true })
    const { list, value, after, names } = draft
    const path = [...list, ...(names ?? []).map((name) => name.trim())]
    const failure = names
      ? await config.saveName({ kind: 'add', path, value })
      : await config.saveList({ kind: 'add', list, value, after })
    if (failure) update(id, { failure, isSaving: false })
    else cancel(id)
    return !failure
  }

  return { drafts, of, namedOf, add, addNamed, setName, setValue, change, cancel, save }
})
