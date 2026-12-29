import type { ActionInfo } from '@/bindings/ActionInfo'
import type { ConfigState } from '@/bindings/ConfigState'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { Origin } from '@/bindings/Origin'
import { chordKey, parseChord } from './chord'
import { valueIn } from './json'

/** The value that turns off what the same keys did before. */
export const UNBIND = 'unbind'

export interface Keybind {
  chord: string
  value: JsonValue
  /** Null when the files can't be read. */
  origin: Origin | null
  /** Another spelling of the same keys. Umbriel uses only one of them. */
  clash?: { with: string; wins: boolean }
}

export interface KeybindGroup {
  kind: 'action' | 'other' | 'submap' | 'off'
  /** As Umbriel calls it, or the name of the submap. */
  name: string
  keybinds: Keybind[]
}

export const isOff = ({ value }: Pick<Keybind, 'value'>) => value === UNBIND

export const modKeyOf = (values: unknown) => (valueIn(values, ['general', 'mod_key']) as string | null) ?? 'Super'

/** In the order in which Umbriel reads them: by file, then by their bytes. */
export function keybindsOf({ values, tree }: ConfigState): Keybind[] {
  const modKey = modKeyOf(values)
  const files = new Map(tree?.files.map((file, index) => [file.path, index]))
  const origins = new Map<string, Origin>()
  const rank = (origin: Origin | null | undefined) => (origin ? (files.get(origin.file) ?? 0) : -1)
  for (const origin of tree?.origins ?? []) {
    const [table, chord] = origin.path
    // One with options has an origin for each of them.
    if (table === 'keybinds' && chord && rank(origin) > rank(origins.get(chord))) origins.set(chord, origin)
  }
  const found = Object.entries(Object(valueIn(values, ['keybinds'])) as Record<string, JsonValue>)
    .filter(([, value]) => value !== null)
    .map(([chord, value]): Keybind => ({ chord, value, origin: origins.get(chord) ?? null }))
    .sort((a, b) => rank(a.origin) - rank(b.origin) || (a.chord < b.chord ? -1 : 1))

  const spellings = new Map<string, Keybind[]>()
  for (const keybind of found) {
    const key = chordKey(keybind.chord, modKey)
    spellings.set(key, [...(spellings.get(key) ?? []), keybind])
  }
  for (const same of spellings.values()) {
    const last = same.at(-1)!
    const others = same.slice(0, -1).filter((keybind) => !isOff(keybind))
    for (const other of others) other.clash = { with: last.chord, wins: false }
    if (others.length && !isOff(last)) last.clash = { with: others.at(-1)!.chord, wins: true }
  }
  return found
}

/** What happens on press or, when nothing does, on release. */
export function actionOf(value: JsonValue): { name: string; rest: string; isRelease: boolean } {
  const { action, release } = tableOf(value)
  const text = String(action ?? release ?? '')
  const [, name = '', rest = ''] = /^(\S*)\s*([^]*)$/.exec(text) ?? []
  return { name, rest, isRelease: action === undefined && release !== undefined }
}

export function groupsOf(keybinds: Keybind[], actions: ActionInfo[]): KeybindGroup[] {
  const places = new Map(actions.map(({ name }, index) => [name, index]))
  const place = ({ value }: Keybind) => places.get(actionOf(value).name) ?? actions.length
  const sorted = [...keybinds].sort(
    (a, b) => place(a) - place(b) || a.chord.localeCompare(b.chord, 'en', { numeric: true }),
  )
  const groups = new Map<string, KeybindGroup>()
  for (const keybind of sorted) {
    const submap = parseChord(keybind.chord)?.submap
    const group = actions[place(keybind)]?.group
    const [kind, name]: [KeybindGroup['kind'], string] = isOff(keybind)
      ? ['off', '']
      : submap ? ['submap', submap] : group ? ['action', group] : ['other', '']
    const id = `${kind}\n${name}`
    if (!groups.has(id)) groups.set(id, { kind, name, keybinds: [] })
    groups.get(id)!.keybinds.push(keybind)
  }
  const order = ['action', 'other', 'submap', 'off']
  return [...groups.values()].sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind))
}

/** Everything a search can find a keybind by. */
export function keybindText(chord: string, value: JsonValue, actions: ActionInfo[]): string {
  const { action, release } = tableOf(value)
  const used = [action, release].filter((text) => typeof text === 'string')
  const helps = used.map((text) => actions.find(({ name }) => name === text.split(/\s/)[0])?.description)
  return [chord, ...used, ...helps].join('\n')
}

/** The keybind that already has these keys. Those that are only turned off are free. */
export function takenBy(keybinds: Keybind[], chord: string, modKey: string, own?: string): Keybind | undefined {
  const key = chordKey(chord, modKey)
  return keybinds.find((other) => other.chord !== own && !isOff(other) && chordKey(other.chord, modKey) === key)
}

/** Written like the line that turns these keys off, so that it takes its place. */
export function spellingFor(keybinds: Keybind[], chord: string, modKey: string): string {
  const key = chordKey(chord, modKey)
  return keybinds.find((other) => isOff(other) && chordKey(other.chord, modKey) === key)?.chord ?? chord
}

export function tableOf(value: JsonValue): Record<string, JsonValue | undefined> {
  const isTable = typeof value === 'object' && value !== null && !Array.isArray(value)
  return isTable ? { ...value } : { action: value ?? undefined }
}

/** The keybind with one of its fields changed. Plain when only the action is left. */
export function withField(value: JsonValue, key: string, next: JsonValue, initial: JsonValue): JsonValue {
  const table = tableOf(value)
  if (next === null || next === initial) delete table[key]
  else table[key] = next
  const keys = Object.keys(table)
  return keys.length === 1 && keys[0] === 'action' ? table.action! : (table as JsonValue)
}

/** Umbriel ignores a keybind that does nothing. */
export function isComplete(value: JsonValue): boolean {
  const { action, release } = tableOf(value)
  return !!action || !!release
}
