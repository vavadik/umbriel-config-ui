import type { Change } from '@/bindings/Change'
import type { ConfigFile } from '@/bindings/ConfigFile'
import type { EntryRef } from '@/bindings/EntryRef'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { ListEntry } from '@/bindings/ListEntry'
import type { Action } from '@/bindings/Action'
import { parse } from 'smol-toml'
import { isSame, removeIn, setIn, valueIn } from './json'
import { hasConditions } from './matching'
import { isSamePath } from './schema-path'
import type { Setting } from './sections'

export interface ListKind {
  /** The key of its name in `list.names`. */
  name: string
  /** Any one of these groups must be there. */
  required: string[][]
  /** An entry without conditions applies to everything. */
  conditions: boolean
  /** For entries with a name instead of a place: what to ask for, as keys of `names.fields`. */
  names?: string[]
  /** The entry is just a value, called this in `names.fields`. */
  value?: string
  /** What the value is before anything is typed. */
  start?: JsonValue
  /** Added without any settings. */
  isEmpty?: boolean
  /** A key of `names.help`. */
  help?: string
}

/** The curve a new one starts as, which is the usual one of web browsers. */
export const EASE = [0.25, 0.1, 0.25, 1]

export const LIST_KINDS: Record<string, ListKind> = {
  window_rule: { name: 'window_rule', required: [], conditions: true },
  layer_rule: { name: 'layer_rule', required: [], conditions: true },
  security_context_rule: { name: 'security_context_rule', required: [['allow_globals']], conditions: false },
  scratchpad: { name: 'scratchpad', required: [['name']], conditions: false },
  workspace: { name: 'workspace', required: [['name'], ['index']], conditions: false },
  'input.device': { name: 'device', required: [['name']], conditions: false },
  'effects.preset.<name>.passes': { name: 'pass', required: [['shader']], conditions: false },
}

function isEmpty(value: unknown): boolean {
  if (typeof value === 'string') return value.trim() === ''
  return value === null || value === undefined || (Array.isArray(value) && value.length === 0)
}

/** What has a name of its own, by the schema path that ends with the name. */
const NAME_KINDS: Record<string, ListKind> = Object.fromEntries(
  Object.entries({
    'environment.<name>': { name: 'variable', value: 'value', start: '' },
    'animation.beziers.<name>': { name: 'curve', value: 'shape', start: EASE },
    'animation.springs.<name>': { name: 'spring', required: [['damping', 'stiffness']] },
    'effects.preset.<name>': { name: 'preset', required: [['kind', 'shader'], ['kind', 'passes']] },
    'effects.pool.<name>': { name: 'pool', required: [['kind', 'choose']] },
    'output.<name>': { name: 'display', isEmpty: true, help: 'display' },
    'global_shortcuts.<name>.<name>': { name: 'app_shortcut', names: ['app', 'shortcut'], value: 'keys', help: 'shortcut' },
  } as Record<string, Partial<ListKind> & { name: string }>).map(([path, kind]) => [
    path,
    { names: ['name'], required: [], conditions: false, ...kind },
  ]),
)

export function kindOf(schemaPath: string): ListKind | undefined {
  return LIST_KINDS[schemaPath] ?? NAME_KINDS[schemaPath]
}

/** The fields an entry can't be added without. An entry that is just a value has the field "". */
export function missing(kind: ListKind, value: unknown): string[] {
  // A variable may well be empty.
  if (kind.value) return value !== kind.start && isEmpty(value) ? [''] : []
  const lacking = kind.required.map((group) => group.filter((field) => isEmpty(Object(value)[field])))
  return lacking.some((fields) => fields.length === 0) ? [] : (lacking[0] ?? [])
}

/** The entry's value after these changes. Throws when a text isn't TOML. */
export function changedValue(value: JsonValue, changes: Change[]): JsonValue {
  return changes.reduce((value, { path, action }) => {
    if (action.kind === 'reset') return removeIn(value, path)
    return setIn(value, path, action.kind === 'set' ? action.value : (parse(`x = ${action.value}`).x as JsonValue))
  }, value)
}

/** A rule without conditions applies to everything, which is rarely what someone wants. */
export function appliesToAll(schemaPath: string, value: JsonValue): boolean {
  return !!LIST_KINDS[schemaPath]?.conditions && !hasConditions(value)
}

export function refOf({ file, list, index, value }: ListEntry): EntryRef {
  return { file, list, index, was: value }
}

/** Where an entry is now that its list has changed. Null when it is gone. */
export function locate(ref: EntryRef, before: ListEntry[], now: ListEntry[]): EntryRef | null {
  const inList = ({ list }: ListEntry) => isSamePath(list, ref.list)
  const inFile = (entry: ListEntry) => inList(entry) && entry.file === ref.file
  const distance = (entry: ListEntry) => (inFile(entry) ? Math.abs(entry.index - ref.index) : Infinity)
  const same = now.filter((entry) => inList(entry) && isSame(entry.value, ref.was)).sort((a, b) => distance(a) - distance(b))
  if (same[0]) return refOf(same[0])
  // One that was edited is still at its place.
  const isEdited = before.filter(inFile).length === now.filter(inFile).length
  const entry = isEdited && now.find((entry) => inFile(entry) && entry.index === ref.index)
  return entry ? refOf(entry) : null
}

export function isEditable(entry: ListEntry, files: ConfigFile[]): boolean {
  return !entry.inline && !files.find((file) => file.path === entry.file)?.read_only
}

export interface MovePlace {
  beside: ListEntry
  below: boolean
}

/** What to put an entry beside, so that it ends up at this place. Null when no file there can be changed. */
export function placeFor(entries: ListEntry[], files: ConfigFile[], from: number, to: number): MovePlace | null {
  const entry = entries[from]
  if (!entry || !isEditable(entry, files) || from === to || to < 0 || to >= entries.length) return null
  const others = entries.filter((_, index) => index !== from)
  const places = [
    { beside: others[to - 1], below: true },
    { beside: others[to], below: false },
  ].filter((place): place is MovePlace => !!place.beside && isEditable(place.beside, files))
  return places.find((place) => place.beside.file === entry.file) ?? places[0] ?? null
}

/** A workspace has either a name or a number, and the control for both stands for one setting. */
export const IDENTITY = 'name|index'

/** The two fields as one setting. */
export function withIdentity(settings: Setting[], label: string): Setting[] {
  const name = settings.find((setting) => setting.schemaPath === 'workspace[].name')
  const index = settings.find((setting) => setting.schemaPath === 'workspace[].index')
  if (!name || !index) return settings
  const identity: Setting = {
    ...name,
    field: [IDENTITY],
    control: 'kind',
    description: { ...name.description, label },
    option: { ...index.option, type: 'int_or_string' },
    value: index.value ?? name.value,
  }
  return settings.filter((setting) => setting !== index).map((setting) => (setting === name ? identity : setting))
}

/** A preset has either one shader or several passes, and this makes the first of them. */
const FIRST_PASS = 'passes.0.shader'

export function withFirstPass(settings: Setting[], label: string): Setting[] {
  return settings.map((setting) =>
    setting.schemaPath !== 'effects.preset.<name>.passes'
      ? setting
      : {
          ...setting,
          field: [FIRST_PASS],
          control: 'path',
          option: { ...setting.option, type: 'string', format: 'path' },
          description: { ...setting.description, label },
          value: valueIn(setting.value, ['0', 'shader']),
        },
  )
}

/** What to change inside the entry when this setting changes. */
export function entryChanges({ field }: Setting, action: Action): Change[] {
  if (field[0] === FIRST_PASS) {
    const passes: Action = action.kind === 'set' ? { kind: 'set', value: [{ shader: action.value }] } : { kind: 'reset' }
    return [{ path: ['passes'], action: passes }]
  }
  if (field[0] !== IDENTITY) return [{ path: field, action }]
  const isNumber = action.kind === 'set' && typeof action.value === 'number'
  const [other, own] = isNumber ? ['name', 'index'] : ['index', 'name']
  return [
    { path: [other!], action: { kind: 'reset' } },
    { path: [own!], action },
  ]
}
