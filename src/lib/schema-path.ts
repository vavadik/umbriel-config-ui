// Imported by scripts/check-descriptions.ts too, which Node runs directly, so keep "@/" imports type-only.
import type { SchemaOption } from '@/bindings/SchemaOption'

/** Stands for a name the user chose, such as a monitor. */
export const NAME = '<name>'
/** Stands for one entry of a list. */
export const ENTRY = '[]'

/** `window_rule[].match.app_id` -> `window_rule`, `[]`, `match`, `app_id` */
export function splitSchemaPath(path: string): string[] {
  return path.replaceAll(ENTRY, `.${ENTRY}`).split('.')
}

export function isContainer(option: Pick<SchemaOption, 'type'>): boolean {
  return option.type === 'table' || option.type === 'map'
}

/** Workspaces, scratchpads and monitors repeat the general layout settings, which are described once. */
export function sharedLayoutPath(path: string): string | null {
  return path.match(/^(?:workspace\[\]|scratchpad\[\]|output\.<name>)\.(layout\..+)$/)?.[1] ?? null
}
