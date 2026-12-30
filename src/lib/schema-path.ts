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

export function isSamePath(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((key, index) => key === b[index])
}

/** Settings that repeat others and are described with them. `*` stands for any of several. */
const REPEATED: [RegExp, string[]][] = [
  [/^(?:workspace\[\]|scratchpad\[\]|output\.<name>)\.(?=layout\.)/, ['']],
  [/^window_rule\[\]\.(?=animation\.)/, ['']],
  [/^animation\.[^.*]+\.(?=(?:enabled|duration_ms|curve|effect)$)/, ['animation.*.']],
  [/^(hot_corners|hot_edges)\.[^.*]+\./, ['$1.*.']],
  [/^input\.device\[\]\./, ['input.touchpad.', 'input.mouse.', 'input.keyboard.']],
]

/** Where the description of a setting may be, the most exact first. */
export function describedPaths(path: string): string[] {
  const paths = [path]
  // The list grows meanwhile, so a rule can follow on another one.
  for (const path of paths) {
    for (const [pattern, others] of REPEATED) {
      if (pattern.test(path)) paths.push(...others.map((other) => path.replace(pattern, other)))
    }
  }
  return paths
}
