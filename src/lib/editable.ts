import type { ConfigState } from '@/bindings/ConfigState'
import type { Setting } from './sections'
import { ENTRY, isContainer, NAME } from './schema-path'

/** The menu entry for a setting without a value. No real value can be this. */
export const UNSET = '\0'

export type Blocked = 'saving_off' | 'noctalia' | 'permission' | 'parent' | 'needs_restart' | 'later'

/** These can leave a display unusable, so they need a way back. */
const RISKY = ['enabled', 'mode', 'scale', 'transform', 'position', 'hdr', 'bit_depth']

export function isRisky({ path }: Setting): boolean {
  return path[0] === 'output' && RISKY.includes(path[2]!)
}

/** Null when the setting can be changed. */
export function blockedReason(setting: Setting, state: ConfigState): Blocked | null {
  const { path, schemaPath, option, origin } = setting
  if (!state.can_save) return 'saving_off'
  const isNamed = schemaPath.endsWith(NAME) || ['include', 'keybinds', 'global_shortcuts'].includes(path[0]!)
  const isGroup = isContainer(option) || option.type === 'array_of_tables'
  if (schemaPath.includes(ENTRY) || isNamed || isGroup || isRisky(setting)) return 'later'
  if (setting.needsRestart) return 'needs_restart'
  const readOnly = origin && state.tree?.files.find((file) => file.path === origin.file)?.read_only
  if (readOnly) return readOnly
  const isAbove = (other: string[]) => other.length < path.length && other.every((key, index) => key === path[index])
  return state.tree?.origins.some((other) => isAbove(other.path)) ? 'parent' : null
}
