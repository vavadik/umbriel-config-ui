import type { Action } from '@/bindings/Action'
import type { ConfigState } from '@/bindings/ConfigState'
import type { Display } from '@/bindings/Display'
import type { SaveResult } from '@/bindings/SaveResult'
import type { Trial } from '@/bindings/Trial'
import type { TrialEnded } from '@/bindings/TrialEnded'
import type { TrialStart } from '@/bindings/TrialStart'
import { isRisky } from '@/lib/editable'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { buildSections, type Setting } from '@/lib/sections'
import { defineStore } from 'pinia'
import { computed, reactive, ref, shallowReactive, shallowRef } from 'vue'

export type Notice =
  | { kind: 'saved' | 'undone' | 'not_applied'; labels: string[] }
  | { kind: 'timed_out' }
  /** A killed app left a display setting behind. */
  | { kind: 'leftover'; path: string[] }
  /** For something that has no row of its own to show it. */
  | { kind: 'failed'; failure: Failure }

export const useConfigStore = defineStore('config', () => {
  const status = ref<'loading' | 'ready' | 'failed'>('loading')
  /** True while newer settings are being read; the current ones stay visible. */
  const reloading = ref(false)
  const state = shallowRef<ConfigState | null>(null)
  const error = shallowRef<Failure | null>(null)
  const notice = shallowRef<Notice | null>(null)
  /** The display setting being tried right now. */
  const trial = shallowRef<(Trial & { setting: Setting }) | null>(null)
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

  const displays = shallowRef<Display[]>([])

  /** Without them, a display's mode is just typed. */
  async function readDisplays() {
    displays.value = await ipc.listDisplays().catch(() => null) ?? []
  }

  function displayNamed(name: string): Display | undefined {
    const byConfig = displays.value.find((display) => display.config_name === name)
    return byConfig ?? displays.value.find((display) => display.name === name)
  }

  /** Runs one change at a time, in order. */
  function enqueue(work: () => Promise<void>): Promise<void> {
    const done = queue.then(work)
    queue = done
    return done
  }

  /** Umbriel leaves out some values that no file sets, such as those of a display. */
  function valueOf(setting: Setting): unknown {
    const change = pending.get(keyOf(setting.path))
    if (change) return change.value
    return setting.value ?? (setting.needsRestart ? null : setting.option.default)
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
        const change = { path: setting.path, action }
        const start: TrialStart = isRisky(setting)
          ? await ipc.startTrial(change)
          : { kind: 'saved', value: await ipc.save({ kind: 'values', value: [change] }) }
        if (start.kind === 'trial') {
          trial.value = { ...start.value, setting }
          return
        }
        await show(start.value, 'saved', [setting.description.label])
      } catch (reason) {
        const failure = toFailure(reason)
        if (isLatest()) errors.set(key, failure)
        if (failure.code === 'save_file_changed') await load()
      }
      if (isLatest()) pending.delete(key)
    })
  }

  async function keepTrial() {
    const current = trial.value
    if (!current) return
    try {
      const result = await ipc.keepTrial(current.id)
      endTrial(current.id)
      await show(result, 'saved', [current.setting.description.label])
    } catch (reason) {
      endTrial(current.id)
      errors.set(keyOf(current.path), toFailure(reason))
    }
  }

  async function revertTrial() {
    const current = trial.value
    if (!current) return
    await attempt(async () => void (state.value = await ipc.revertTrial(current.id)))
    endTrial(current.id)
  }

  function onTrialEnded({ id, end }: TrialEnded) {
    if (trial.value?.id !== id) return
    if (end.kind === 'timed_out') notice.value = { kind: 'timed_out' }
    if (end.kind === 'failed') notice.value = { kind: 'failed', failure: end.message }
    // The answer to Keep or Go back brings the new state itself.
    if (end.kind === 'timed_out' || end.kind === 'failed') {
      endTrial(id)
      void load()
    }
  }

  function endTrial(id: number) {
    if (trial.value?.id !== id) return
    pending.delete(keyOf(trial.value.path))
    trial.value = null
  }

  async function findLeftover() {
    // When this fails, loading the settings fails too and says why.
    const path = await ipc.leftoverTrial().catch(() => null)
    if (path) notice.value = { kind: 'leftover', path }
  }

  function closeNotice() {
    // Otherwise the next start would offer it again.
    if (notice.value?.kind === 'leftover') void ipc.forgetLeftover()
    notice.value = null
  }

  function clearLeftover(): Promise<void> {
    notice.value = null
    return enqueue(() => attempt(async () => void (state.value = await ipc.clearLeftover())))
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

  async function show(result: SaveResult, kind: 'saved' | 'undone', labels: string[]) {
    notice.value = { kind: result.applied ? kind : 'not_applied', labels }
    if (result.state) state.value = result.state
    // It is saved, but reading the settings failed.
    else await load()
  }

  function labelOf(path: string[]): string {
    const settings = sections.value.flatMap(({ cards }) => cards.flatMap((card) => card.settings))
    return settings.find((setting) => keyOf(setting.path) === keyOf(path))?.description.label ?? path.join('.')
  }

  return {
    displays,
    readDisplays,
    displayNamed,
    status,
    reloading,
    state,
    error,
    notice,
    trial,
    locale,
    sections,
    load,
    valueOf,
    errorOf,
    save,
    keepTrial,
    revertTrial,
    onTrialEnded,
    findLeftover,
    closeNotice,
    clearLeftover,
    undo,
    createConfig,
    clearOverride,
  }
})

function keyOf(path: string[]): string {
  return path.join('\n')
}
