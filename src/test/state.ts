import type { ConfigState } from '@/bindings/ConfigState'
import type { ConfigTree } from '@/bindings/ConfigTree'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { Schema } from '@/bindings/Schema'
import type { SchemaOption } from '@/bindings/SchemaOption'
import { isContainer } from '@/lib/schema-path'
import savedSchema from '../../src-tauri/tests/fixtures/schema.json'

type Values = { [key: string]: JsonValue }

export const schema: Schema = {
  ...savedSchema,
  options: (savedSchema.options as Parameters<typeof makeOption>[0][]).map(makeOption),
}

export function makeOption(option: Partial<SchemaOption> & Pick<SchemaOption, 'path' | 'type'>): SchemaOption {
  return { format: null, values: null, min: null, max: null, default: null, ...option }
}

/** What Umbriel reports for an empty config: unset options are null, unset maps and lists are absent. */
export function defaultValues(options: SchemaOption[] = schema.options): Values {
  const values: Values = {}
  for (const option of options) {
    if (/[<[]/.test(option.path) || option.type === 'array_of_tables' || option.path.startsWith('include')) continue
    if (isContainer(option)) continue
    setValue(values, option.path.split('.'), option.default)
  }
  return values
}

export function setValue(values: Values, path: string[], value: JsonValue): Values {
  const [last, ...parents] = [...path].reverse()
  let target = values
  for (const key of parents.reverse()) target = (target[key] ??= {}) as Values
  target[last!] = value
  return values
}

export function makeTree(tree: Partial<ConfigTree> = {}): ConfigTree {
  return { files: [], includes: [], origins: [], empty_tables: [], entries: [], ...tree }
}

export function makeState(state: Partial<ConfigState> = {}): ConfigState {
  return {
    schema,
    config_path: '/home/me/.config/umbriel/config.toml',
    is_user_config: true,
    diagnostics: [],
    values: defaultValues(state.schema?.options),
    overridden: [],
    tree: makeTree(),
    tree_error: null,
    mismatched_lists: [],
    can_save: true,
    undo: null,
    ...state,
  }
}
