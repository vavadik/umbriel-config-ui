import type { Change } from '@/bindings/Change'
import type { ConfigFile } from '@/bindings/ConfigFile'
import type { EntryRef } from '@/bindings/EntryRef'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { ListEntry } from '@/bindings/ListEntry'
import type { Action } from '@/bindings/Action'
import { parse } from 'smol-toml'
import { removeIn, setIn } from './json'
import { hasConditions } from './matching'
import type { Setting } from './sections'

export interface ListKind {
  /** The key of its name in `list.names`. */
  name: string
  /** Any one of these groups must be there. */
  required: string[][]
  /** An entry without conditions applies to everything. */
  conditions: boolean
}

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

/** The fields an entry can't be added without. */
export function missing(kind: ListKind, value: unknown): string[] {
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

/** What to change inside the entry when this setting changes. */
export function entryChanges({ field }: Setting, action: Action): Change[] {
  if (field[0] !== IDENTITY) return [{ path: field, action }]
  const isNumber = action.kind === 'set' && typeof action.value === 'number'
  const [other, own] = isNumber ? ['name', 'index'] : ['index', 'name']
  return [
    { path: [other!], action: { kind: 'reset' } },
    { path: [own!], action },
  ]
}
