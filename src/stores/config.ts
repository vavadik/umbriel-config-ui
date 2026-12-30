import type { Action } from '@/bindings/Action'
import type { Change } from '@/bindings/Change'
import type { ConfigState } from '@/bindings/ConfigState'
import type { EntryRef } from '@/bindings/EntryRef'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { ListChange } from '@/bindings/ListChange'
import type { NameChange } from '@/bindings/NameChange'
import type { Request } from '@/bindings/Request'
import type { DisplayTrial } from '@/bindings/DisplayTrial'
import type { Display } from '@/bindings/Display'
import type { SaveResult } from '@/bindings/SaveResult'
import type { Trial } from '@/bindings/Trial'
import type { TrialEnded } from '@/bindings/TrialEnded'
import type { TrialSubject } from '@/bindings/TrialSubject'
import type { TrialStart } from '@/bindings/TrialStart'
import type { UndoLabel } from '@/bindings/UndoLabel'
import { isRisky } from '@/lib/editable'
import { appliesToAll, changedValue, entryChanges, refOf } from '@/lib/entries'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { allCards, buildSections, type Setting } from '@/lib/sections'
import { isSame } from '@/lib/json'
import { modKeyOf } from '@/lib/keybinds'
import type { Use } from '@/lib/uses'
import { placeOf as findPlace, type Place } from '@/lib/places'
import { isSamePath } from '@/lib/schema-path'
import { defineStore } from 'pinia'
import { useI18n } from 'vue-i18n'
import { computed, reactive, ref, shallowReactive, shallowRef } from 'vue'

/** Of settings, or a key of `transfer.name`. */
export type Labels = string[] | Exclude<UndoLabel['kind'], 'settings'>

export type Notice =
  | { kind: 'saved' | 'undone' | 'not_applied'; labels: Labels }
  | { kind: 'exported'; target: string }
  | { kind: 'timed_out'; subject: TrialSubject['kind'] }
  /** For something that has no row of its own to show it. */
  | { kind: 'failed'; failure: Failure }

export const useConfigStore = defineStore('config', () => {
  const i18n = useI18n()
  const status = ref<'loading' | 'ready' | 'failed'>('loading')
  /** True while newer settings are being read; the current ones stay visible. */
  const reloading = ref(false)
  const state = shallowRef<ConfigState | null>(null)
  const error = shallowRef<Failure | null>(null)
  const notice = shallowRef<Notice | null>(null)
  /** What a killed app was trying and left behind. Offered until there is an answer. */
  const leftover = shallowRef<TrialSubject | null>(null)
  /** What is being tried right now, and how to name it once it is kept. */
  const trial = shallowRef<(Trial & { labels: Labels; onKept?: () => void }) | null>(null)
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

  /** Asks Rust for something after all waiting changes. Rejects like the question itself. */
  function ask<T>(question: () => Promise<T>): Promise<T> {
    const done = queue.then(question)
    queue = done.catch(() => {})
    return done
  }

  /** A readable name for any setting. */
  function placeOf(path: string[]): Place {
    const options = state.value?.schema.options ?? []
    return findPlace(path, { options, sections: sections.value, locale: locale.value, t: i18n.t })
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

  /** Asked before a rule starts to apply to everything. */
  const question = shallowRef<{ list: string; answer: (yes: boolean) => void } | null>(null)

  function askAboutAll(list: string): Promise<boolean> {
    question.value?.answer(false)
    return new Promise((resolve) => {
      const answer = (yes: boolean) => {
        question.value = null
        resolve(yes)
      }
      question.value = { list, answer }
    })
  }

  /** The edits of each entry that aren't saved yet. */
  const waiting = new Map<string, Change[][]>()

  /** What the entry becomes once these are saved. */
  function foresee(value: JsonValue, edits: Change[][]): JsonValue {
    return edits.reduce((value, changes) => {
      try {
        return changedValue(value, changes)
      } catch {
        // Rust says what is wrong with it.
        return value
      }
    }, value)
  }

  /** Every way of changing a field of an entry goes through here, so the question is never missed. */
  async function save(setting: Setting, action: Action): Promise<void> {
    const { entry } = setting
    if (!entry) return send(setting, action, null)
    const key = keyOf([entry.file, ...entry.list, String(entry.index)])
    const edit = entryChanges(setting, action)
    const before = foresee(entry.value, waiting.get(key) ?? [])
    const after = foresee(before, [edit])
    const list = setting.schemaPath.split('[]')[0]!
    // Earlier edits may be saved before there is an answer.
    const ref = refOf(entry)
    expected.add(ref)
    if (!appliesToAll(list, before) && appliesToAll(list, after) && !(await askAboutAll(list))) {
      expected.delete(ref)
      return
    }
    waiting.set(key, [...(waiting.get(key) ?? []), edit])
    await send(setting, action, ref)
    waiting.set(key, waiting.get(key)!.filter((other) => other !== edit))
  }

  function send(setting: Setting, action: Action, entry: EntryRef | null): Promise<void> {
    const key = keyOf(setting.path)
    const id = ++changes
    errors.delete(key)
    if (action.kind !== 'set_toml') {
      pending.set(key, { value: action.kind === 'set' ? action.value : setting.option.default, id })
    }
    const change = { path: setting.path, action }
    const request: Request = entry
      ? { kind: 'list', value: { kind: 'edit', entry, changes: entryChanges(setting, action) } }
      : { kind: 'values', value: [change] }
    const settle = follow(request)
    return enqueue(async () => {
      const isLatest = () => (pending.get(key)?.id ?? id) === id
      try {
        const start: TrialStart = isRisky(setting)
          ? await ipc.startTrial(change)
          : { kind: 'saved', value: await ipc.save(request) }
        if (start.kind === 'trial') {
          trial.value = { ...start.value, labels: [setting.description.label] }
          return
        }
        await show(start.value, 'saved', [setting.description.label])
        settle(true)
      } catch (reason) {
        settle(false)
        const failure = toFailure(reason)
        // The entry may be somewhere else now, so its row is no place for this.
        if (failure.code === 'list_changed') notice.value = { kind: 'failed', failure }
        else if (isLatest()) errors.set(key, failure)
        await catchUp(failure)
      }
      if (isLatest()) pending.delete(key)
    })
  }

  /** Reads the files again when they aren't what the app thought. */
  async function catchUp({ code }: Failure) {
    if (code === 'save_file_changed' || code === 'list_changed') await load()
  }

  /** The entries that waiting changes are about, as they are expected to be by then. */
  const expected = new Set<EntryRef>()

  /** Once an edit is saved, the next ones for the same entry have to expect its new value. */
  function follow(request: Request): (isSaved: boolean) => void {
    if (request.kind !== 'list') return () => {}
    const change = request.value
    const refs = change.kind === 'add' ? [change.after] : [change.entry, change.kind === 'move' ? change.beside : null]
    const used = refs.filter((ref) => ref !== null)
    used.forEach((ref) => expected.add(ref))
    return (isSaved) => {
      used.forEach((ref) => expected.delete(ref))
      if (!isSaved || change.kind !== 'edit') return
      const ref = change.entry
      const isSameEntry = (other: Omit<EntryRef, 'was'>) =>
        other.file === ref.file && other.index === ref.index && isSamePath(other.list, ref.list)
      const now = state.value?.tree?.entries.find(isSameEntry)
      for (const other of expected) {
        if (now && isSameEntry(other) && isSame(other.was, ref.was)) other.was = now.value
      }
    }
  }

  /** How many changes that move entries are waiting, for each list. */
  const moving = reactive(new Map<string, number>())
  const isListBusy = (list: string[]) => (moving.get(keyOf(list)) ?? 0) > 0

  /** Adds, removes or moves an entry. Gives back what went wrong, if anything. */
  async function saveList(change: Exclude<ListChange, { kind: 'edit' }>): Promise<Failure | null> {
    const list = change.kind === 'add' ? change.list : change.entry.list
    const key = keyOf(list)
    const settle = follow({ kind: 'list', value: change })
    let failure: Failure | null = null
    moving.set(key, (moving.get(key) ?? 0) + 1)
    await enqueue(async () => {
      try {
        await show(await ipc.save({ kind: 'list', value: change }), 'saved', [labelOf(list)])
        // The places have changed, so these would show up at the wrong entry.
        for (const other of [...errors.keys()]) if (other.startsWith(`${key}\n`)) errors.delete(other)
      } catch (reason) {
        failure = toFailure(reason)
        await catchUp(failure)
        if (change.kind !== 'add') notice.value = { kind: 'failed', failure }
      }
      settle(false)
      moving.set(key, moving.get(key)! - 1)
    })
    return failure
  }

  /** Names that are about to change. */
  const naming = reactive(new Set<string>())
  const isNameBusy = (path: string[]) => path.some((_, index) => naming.has(keyOf(path.slice(0, index + 1))))

  /** Adds, renames or removes something with a name. Gives back what went wrong, if anything. */
  async function saveName(change: NameChange): Promise<Failure | null> {
    const key = keyOf(change.path)
    let failure: Failure | null = null
    naming.add(key)
    await enqueue(async () => {
      try {
        await show(await ipc.save({ kind: 'name', value: change }), 'saved', [change.path.at(-1)!])
        for (const other of [...errors.keys()]) if (`${other}\n`.startsWith(`${key}\n`)) errors.delete(other)
      } catch (reason) {
        failure = toFailure(reason)
        await catchUp(failure)
      }
      naming.delete(key)
    })
    return failure
  }

  /** The places that use a name, shown because it can't change before they do. */
  const uses = shallowRef<{ name: string; uses: Use[] } | null>(null)

  /** What `Mod` stands for in shortcuts. */
  const modKey = computed(() => modKeyOf(state.value?.values))

  /** When everything the user changed is saved. */
  const idle = () => queue

  /** Writes what a preview showed. Gives back what went wrong, if anything. */
  async function applyImport(preview: number, kind: 'import' | 'restore' | 'includes'): Promise<Failure | null> {
    let failure: Failure | null = null
    await enqueue(async () => {
      try {
        const start = await ipc.applyImport(preview)
        // Everything may be somewhere else now, so these would show up at the wrong place.
        errors.clear()
        if (start.kind === 'trial') trial.value = { ...start.value, labels: kind }
        else await show(start.value, 'saved', kind)
      } catch (reason) {
        failure = toFailure(reason)
        if (failure.code === 'import_changed') await load()
      }
    })
    return failure
  }

  /** Tries what the Displays page collected. Gives back what went wrong, if anything. */
  async function tryDisplays(request: DisplayTrial, labels: string[], onKept?: () => void): Promise<Failure | null> {
    let failure: Failure | null = null
    await enqueue(async () => {
      try {
        const start = await ipc.tryDisplays(request)
        if (start.kind === 'trial') trial.value = { ...start.value, labels, onKept }
        else await show(start.value, 'saved', labels)
      } catch (reason) {
        failure = toFailure(reason)
        await catchUp(failure)
      }
    })
    return failure
  }

  async function keepTrial() {
    const current = trial.value
    if (!current) return
    try {
      const result = await ipc.keepTrial(current.id)
      current.onKept?.()
      endTrial(current.id)
      await show(result, current.subject.kind === 'undo' ? 'undone' : 'saved', current.labels)
    } catch (reason) {
      endTrial(current.id)
      const failure = toFailure(reason)
      if (current.subject.kind === 'setting') errors.set(keyOf(current.subject.path), failure)
      else notice.value = { kind: 'failed', failure }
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
    if (end.kind === 'timed_out') notice.value = { kind: 'timed_out', subject: trial.value.subject.kind }
    if (end.kind === 'failed') notice.value = { kind: 'failed', failure: end.message }
    // The answer to Keep or Go back brings the new state itself.
    if (end.kind === 'timed_out' || end.kind === 'failed') {
      endTrial(id)
      void load()
    }
  }

  function endTrial(id: number) {
    if (trial.value?.id !== id) return
    const { subject } = trial.value
    if (subject.kind === 'setting') pending.delete(keyOf(subject.path))
    trial.value = null
    // What was tried now has replaced it.
    if (leftover.value) void findLeftover()
  }

  async function findLeftover() {
    // When this fails, loading the settings fails too and says why.
    leftover.value = await ipc.leftoverTrial().catch(() => null) ?? null
  }

  function forgetLeftover() {
    leftover.value = null
    void ipc.forgetLeftover()
  }

  function clearLeftover(): Promise<void> {
    leftover.value = null
    return enqueue(() => attempt(async () => void (state.value = await ipc.clearLeftover())))
  }

  function undo(): Promise<void> {
    return enqueue(async () => {
      const undo = state.value?.undo
      const labels = undo?.kind === 'settings' ? undo.paths.map(labelOf) : (undo?.kind ?? [])
      await attempt(async () => {
        const start = await ipc.undoSave()
        if (start.kind === 'saved') return show(start.value, 'undone', labels)
        notice.value = null
        trial.value = { ...start.value, labels }
      })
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
        for (const path of paths) {
          const start = await ipc.clearOverride(path)
          // The others can be cleared once this one has an answer.
          if (start.kind === 'trial') {
            trial.value = { ...start.value, labels: [setting.description.label] }
            return
          }
          state.value = start.value.state
        }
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

  async function show(result: SaveResult, kind: 'saved' | 'undone', labels: Labels) {
    notice.value = { kind: result.applied ? kind : 'not_applied', labels }
    if (result.state) state.value = result.state
    // It is saved, but reading the settings failed.
    else await load()
  }

  function labelOf(path: string[]): string {
    const cards = sections.value.flatMap(allCards)
    const setting = cards.flatMap((card) => card.settings).find((setting) => isSamePath(setting.path, path))
    const list = cards.flatMap((card) => card.lists).find((list) => isSamePath(list.list, path))
    return setting?.description.label ?? list?.title ?? path.join('.')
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
    ask,
    placeOf,
    applyImport,
    tryDisplays,
    keepTrial,
    revertTrial,
    onTrialEnded,
    findLeftover,
    leftover,
    forgetLeftover,
    clearLeftover,
    undo,
    createConfig,
    clearOverride,
    saveList,
    isListBusy,
    saveName,
    isNameBusy,
    uses,
    modKey,
    idle,
    question,
    askAboutAll,
  }
})

function keyOf(path: string[]): string {
  return path.join('\n')
}
