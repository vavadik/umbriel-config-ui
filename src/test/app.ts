import type { AppMessage } from '@/bindings/AppMessage'
import type { Change } from '@/bindings/Change'
import type { ConfigState } from '@/bindings/ConfigState'
import type { EntryRef } from '@/bindings/EntryRef'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { ListEntry } from '@/bindings/ListEntry'
import type { Request } from '@/bindings/Request'
import type { ConfigFile } from '@/bindings/ConfigFile'
import App from '@/App.vue'
import { createAppI18n } from '@/i18n'
import { removeIn, setIn } from '@/lib/json'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { makeState, makeTree } from './state'

export const MAIN = '/c/config.toml'
export const RULES = '/c/rules.toml'
export const NOCTALIA = '/c/noctalia.toml'
const APP_FOLDER = '/c/umbriel-settings'

export function makeFile(path: string): ConfigFile {
  const isNoctalia = path === NOCTALIA
  return { path, owner: isNoctalia ? 'noctalia' : 'user', optional: false, exists: true, read_only: isNoctalia ? 'noctalia' : null }
}

/** Entries in the order Umbriel reads them, each with its file. */
export function makeEntries(list: string[], entries: [file: string, value: JsonValue][]): ListEntry[] {
  return numbered(entries.map(([file, value]) => ({ list, file, index: 0, line: 1, value, inline: false })))
}

function numbered(entries: ListEntry[]): ListEntry[] {
  const seen = new Map<string, number>()
  return entries.map((entry) => {
    const key = `${entry.file}\n${entry.list.join('\n')}`
    const index = seen.get(key) ?? 0
    seen.set(key, index + 1)
    return { ...entry, index }
  })
}

export function stateWith(entries: ListEntry[], change: Partial<ConfigState> = {}): ConfigState {
  const files = [RULES, NOCTALIA, MAIN].map(makeFile)
  return makeState({ tree: makeTree({ files, entries }), ...change })
}

function changed(value: JsonValue, changes: Change[]): JsonValue {
  return changes.reduce(
    (value, { path, action }) => (action.kind === 'set' ? setIn(value, path, action.value) : removeIn(value, path)),
    value,
  )
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

/** Changes the state the way the Rust side would. */
export function apply(state: ConfigState, request: Request): ConfigState {
  const tree = state.tree!
  const isAt = (entry: ListEntry, ref: EntryRef) =>
    same(entry.list, ref.list) && entry.file === ref.file && entry.index === ref.index && same(entry.value, ref.was)
  const find = (ref: EntryRef) => {
    const at = tree.entries.findIndex((entry) => isAt(entry, ref))
    if (at < 0) {
      throw { code: 'list_changed', params: { list: ref.list.join('.') } } satisfies AppMessage
    }
    return at
  }
  const withEntries = (entries: ListEntry[]) => ({ ...state, tree: { ...tree, entries: numbered(entries) } })
  if (request.kind === 'values') return { ...state, values: changed(state.values, request.value) }
  if (request.kind === 'name') {
    const change = request.value
    const old = change.path.reduce<unknown>((value, key) => Object(value)[key], state.values) as JsonValue
    if (change.kind === 'add') return { ...state, values: setIn(state.values, change.path, change.value) }
    const values = removeIn(state.values, change.path)
    return { ...state, values: change.kind === 'remove' ? values : setIn(values, [...change.path.slice(0, -1), change.to], old) }
  }
  const change = request.value
  const entries = [...tree.entries]
  switch (change.kind) {
    case 'edit': {
      const at = find(change.entry)
      entries[at] = { ...entries[at]!, value: changed(entries[at]!.value, change.changes) }
      return withEntries(entries)
    }
    case 'add': {
      // Without the original, it goes where new entries go.
      const original = change.after && entries.findIndex((entry) => isAt(entry, change.after!))
      const beside = original !== null && original >= 0 ? entries[original] : undefined
      const at = beside ? original! + 1 : entries.length
      const file = beside?.file ?? `${APP_FOLDER}/${change.list[0]}.toml`
      entries.splice(at, 0, { list: change.list, file, index: 0, line: 1, value: change.value, inline: false })
      return withEntries(entries)
    }
    case 'remove':
      entries.splice(find(change.entry), 1)
      return withEntries(entries)
    case 'move': {
      const [from, beside] = [find(change.entry), entries[find(change.beside)]!]
      const [entry] = entries.splice(from, 1)
      entries.splice(entries.indexOf(beside) + Number(change.below), 0, { ...entry!, file: beside.file })
      return withEntries(entries)
    }
  }
}

export interface Options {
  /** Runs before each save; throw a message to refuse it. */
  onSave?: (request: Request) => void | Promise<void>
  /** Answers other commands. */
  answer?: (command: string, payload: unknown) => unknown
  section?: string
}

/** Opens the app on a stand-in for the Rust side that uses whatever is saved. */
export async function openApp(start: ConfigState, { onSave, answer, section }: Options = {}) {
  let state = start
  const calls: string[] = []
  const saves: Request[] = []
  mockWindows('main')
  mockIPC(
    async (command, payload) => {
      if (command.startsWith('plugin:window')) calls.push(command)
      const own = answer?.(command, payload)
      if (own !== undefined) return own
      if (command === 'load_config') {
        calls.push(command)
        return state
      }
      if (command === 'current_theme' || command === 'leftover_trial') return null
      if (command.startsWith('list_') || command === 'suggest_arguments') return []
      if (command === 'save_changes') {
        const { request } = structuredClone(payload) as { request: Request }
        saves.push(request)
        await onSave?.(request)
        state = { ...apply(state, request), undo: { kind: 'settings', paths: [['window_rule']] } }
        return { state, applied: true }
      }
      if (command === 'undo_save') {
        calls.push(command)
        return { kind: 'saved', value: { state, applied: true } }
      }
    },
    { shouldMockEvents: true },
  )
  const app = mount(App, { attachTo: document.body, global: { plugins: [createPinia(), createAppI18n('en')] } })
  await flushPromises()
  if (section) {
    await buttonIn(app, section).trigger('click')
    await flushPromises()
  }
  const set = (next: Partial<ConfigState>) => (state = { ...state, ...next })
  return { app, calls, saves, set, current: () => state }
}

export { clearMocks }

export function buttonIn(app: Pick<VueWrapper, 'findAll'>, name: string) {
  const found = app.findAll('button').find((button) => button.attributes('aria-label') === name || button.text() === name)
  if (!found) throw new Error(`no button "${name}"`)
  return found
}

/** In a menu or dialog, which is drawn outside the app. */
export function outside(name: string, selector = 'button, [role=menuitem], [role=option]'): HTMLElement {
  const all = [...document.body.querySelectorAll<HTMLElement>(selector)]
  const found = all.find((element) => element.textContent!.trim().startsWith(name))
  if (!found) throw new Error(`no "${name}" among: ${all.map((element) => element.textContent!.trim()).join(' | ')}`)
  return found
}

export async function click(element: HTMLElement) {
  element.click()
  await flushPromises()
}

export async function fill(app: VueWrapper, label: string, text: string) {
  const input = app.get<HTMLInputElement>(`main input[aria-label="${label}"]`)
  await input.setValue(text)
  await input.trigger('blur')
  await flushPromises()
}
