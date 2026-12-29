import type { Action } from '@/bindings/Action'
import type { ConfigState } from '@/bindings/ConfigState'
import type { SaveResult } from '@/bindings/SaveResult'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { buildSections, type Setting } from '@/lib/sections'
import { defineStore } from 'pinia'
import { computed, reactive, ref, shallowReactive, shallowRef } from 'vue'

export type Notice =
  | { kind: 'saved' | 'undone' | 'not_applied'; labels: string[] }
  /** For something that has no row of its own to show it. */
  | { kind: 'failed'; failure: Failure }

export const useConfigStore = defineStore('config', () => {
  const status = ref<'loading' | 'ready' | 'failed'>('loading')
  /** True while newer settings are being read; the current ones stay visible. */
  const reloading = ref(false)
  const state = shallowRef<ConfigState | null>(null)
  const error = shallowRef<Failure | null>(null)
  const notice = shallowRef<Notice | null>(null)
  const locale = ref('en')
  const sections = computed(() => (state.value ? buildSections(state.value, locale.value) : []))

  /** What each setting is being changed to, until Umbriel uses it. */
  const pending = reactive(new Map<string, { value: unknown; id: number }>())
  const errors = shallowReactive(new Map<string, Failure>())
  let changes = 0
  let queue: Promise<unknown> = Promise.resolve()

  /** Something changed while the settings were being read. */
  let again = false

  async function load() {
    if (reloading.value) {
      again = true
      return
    }
    reloading.value = true
    if (status.value === 'failed') status.value = 'loading'
    try {
      state.value = await ipc.loadConfig()
      error.value = null
      status.value = 'ready'
    } catch (reason) {
      error.value = toFailure(reason)
      status.value = 'failed'
    } finally {
      reloading.value = false
      if (again) {
        again = false
        void load()
      }
    }
  }

  /** Runs one change at a time, in order. */
  function enqueue(work: () => Promise<void>): Promise<void> {
    const done = queue.then(work)
    queue = done
    return done
  }

  function valueOf(setting: Setting): unknown {
    const change = pending.get(keyOf(setting.path))
    return change ? change.value : setting.value
  }

  function errorOf(setting: Setting): Failure | null {
    return errors.get(keyOf(setting.path)) ?? null
  }

  function save(setting: Setting, action: Action): Promise<void> {
    const key = keyOf(setting.path)
    const id = ++changes
    errors.delete(key)
    if (action.kind !== 'set_toml') {
      pending.set(key, { value: action.kind === 'set' ? action.value : setting.option.default, id })
    }
    return enqueue(async () => {
      const isLatest = () => (pending.get(key)?.id ?? id) === id
      try {
        const result = await ipc.saveChanges([{ path: setting.path, action }])
        show(result, 'saved', [setting.description.label])
      } catch (reason) {
        const failure = toFailure(reason)
        if (isLatest()) errors.set(key, failure)
        if (failure.code === 'save_file_changed') await load()
      }
      if (isLatest()) pending.delete(key)
    })
  }

  function undo(): Promise<void> {
    return enqueue(async () => {
      const paths = state.value?.undo ?? []
      await attempt(async () => show(await ipc.undoSave(), 'undone', paths.map(labelOf)))
    })
  }

  function createConfig(): Promise<void> {
    return enqueue(() => attempt(async () => void (state.value = await ipc.createConfig())))
  }

  /** Drops what `umbriel config set` changed in this setting. */
  function clearOverride(setting: Setting): Promise<void> {
    const isPart = (a: string[], b: string[]) => b.every((key, index) => a[index] === key)
    const paths = (state.value?.overridden ?? []).filter(
      (path) => isPart(path, setting.path) || isPart(setting.path, path),
    )
    return enqueue(() =>
      attempt(async () => {
        for (const path of paths) state.value = await ipc.clearOverride(path)
      }),
    )
  }

  async function attempt(work: () => Promise<void>) {
    try {
      await work()
    } catch (reason) {
      notice.value = { kind: 'failed', failure: toFailure(reason) }
    }
  }

  function show(result: SaveResult, kind: 'saved' | 'undone', labels: string[]) {
    state.value = result.state
    notice.value = { kind: result.applied ? kind : 'not_applied', labels }
  }

  function labelOf(path: string[]): string {
    const settings = sections.value.flatMap(({ cards }) => cards.flatMap((card) => card.settings))
    return settings.find((setting) => keyOf(setting.path) === keyOf(path))?.description.label ?? path.join('.')
  }

  return {
    status,
    reloading,
    state,
    error,
    notice,
    locale,
    sections,
    load,
    valueOf,
    errorOf,
    save,
    undo,
    createConfig,
    clearOverride,
  }
})

function keyOf(path: string[]): string {
  return path.join('\n')
}
