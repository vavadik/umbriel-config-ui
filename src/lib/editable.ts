import type { ConfigState } from '@/bindings/ConfigState'
import type { ListEntry } from '@/bindings/ListEntry'
import type { Setting } from './sections'
import { ENTRY, isContainer, isSamePath } from './schema-path'

/** The menu entry for a setting without a value. No real value can be this. */
export const UNSET = '\0'

export type Blocked = 'saving_off' | 'noctalia' | 'permission' | 'parent' | 'needs_restart' | 'inline' | 'mismatch' | 'later'

/** These can leave a display unusable, so they need a way back. */
const RISKY = ['enabled', 'mode', 'scale', 'transform', 'position', 'hdr', 'bit_depth']

export function isRisky({ path }: Setting): boolean {
  return path[0] === 'output' && RISKY.includes(path[2]!)
}

/** Null when the setting can be changed. */
export function blockedReason(setting: Setting, state: ConfigState): Blocked | null {
  const { path, schemaPath, option, origin } = setting
  if (!state.can_save) return 'saving_off'
  const isGroup = isContainer(option) || option.type === 'array_of_tables'
  if (setting.entry) return blockedEntry(setting.entry, state)
  if (schemaPath.includes(ENTRY) || path[0] === 'include' || isGroup) return 'later'
  if (setting.needsRestart) return 'needs_restart'
  const readOnly = origin && readOnlyReason(origin.file, state)
  if (readOnly) return readOnly
  const isAbove = (other: string[]) => other.length < path.length && other.every((key, index) => key === path[index])
  return state.tree?.origins.some((other) => isAbove(other.path)) ? 'parent' : null
}

/** Why an entry can't be changed. The other reasons come first, because they concern the whole list. */
export function blockedEntry(entry: ListEntry, state: ConfigState): Blocked | null {
  return blockedList(entry.list, state) ?? readOnlyReason(entry.file, state) ?? (entry.inline ? 'inline' : null)
}

export function blockedList(list: string[], state: ConfigState): Blocked | null {
  if (!state.can_save) return 'saving_off'
  return state.mismatched_lists.some((other) => isSamePath(other, list)) ? 'mismatch' : null
}

export function readOnlyReason(file: string, state: ConfigState): Blocked | null {
  return state.tree?.files.find((other) => other.path === file)?.read_only ?? null
}
