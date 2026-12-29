import type { ConfigState } from '@/bindings/ConfigState'
import type { Origin } from '@/bindings/Origin'
import type { Section } from './sections'
import { readOnlyReason } from './editable'
import { NAME } from './schema-path'
import { valueIn } from './json'

/** What a name in the config stands for, if other settings can refer to it. */
export function referredKind(schemaPath: string): 'curve' | 'effect' | null {
  if (/^animation\.(beziers|springs)\.<name>$/.test(schemaPath)) return 'curve'
  return /^effects\.(preset|pool)\.<name>$/.test(schemaPath) ? 'effect' : null
}

/** The names of keybinds are keys to press, and have their own page. */
export const isNamed = (schemaPath: string) => schemaPath.endsWith(NAME) && !schemaPath.startsWith('keybinds.')

/** Every place in the files that sets something of this name. */
export function placesOf(path: string[], { tree }: ConfigState): Pick<Origin, 'file'>[] {
  const isPart = (other: string[]) => path.every((key, index) => other[index] === key)
  if (!tree) return []
  return [
    ...tree.origins.filter((origin) => isPart(origin.path)),
    ...tree.empty_tables.filter((table) => isPart(table.path)),
    ...tree.entries.filter((entry) => isPart(entry.list)),
  ]
}

/** Whether a name can be changed or removed. Umbriel's own names are in no file. */
export function canChangeName(path: string[], state: ConfigState): boolean {
  const places = placesOf(path, state)
  return state.can_save && places.length > 0 && places.every(({ file }) => !readOnlyReason(file, state))
}

const EFFECT_KINDS = ['backdrop', 'border', 'screen', 'cursor']

/** The kind of effect a field takes. */
export function effectKind(schemaPath: string): string {
  if (schemaPath.startsWith('animation.')) return 'animation'
  const field = schemaPath.split('.').at(-1)!
  return EFFECT_KINDS.find((kind) => field.startsWith(kind)) ?? 'window'
}

/** Presets of the right kind, and pools where Umbriel takes them. */
export function effectNames(schemaPath: string, values: unknown): string[] {
  const kind = effectKind(schemaPath)
  const takesPools = !['animation', 'backdrop'].includes(kind) && !schemaPath.endsWith('.overlay')
  const groups = takesPools ? ['preset', 'pool'] : ['preset']
  return groups.flatMap((group) =>
    Object.entries(Object(valueIn(values, ['effects', group])) as object)
      .filter(([, effect]) => Object(effect).kind === kind)
      .map(([name]) => name),
  )
}

const FAMILIES = ['sine', 'quad', 'cubic', 'quart', 'quint', 'expo', 'circ', 'back', 'elastic', 'bounce']
/** From Umbriel's `animation.cpp`. It has no command that lists them. */
const CURVES = [
  ...['linear', 'ease', 'easein', 'easeout', 'easeinout', 'snappy', 'smooth', 'bouncy', 'stiff', 'overshoot'],
  ...FAMILIES.flatMap((family) => ['easein', 'easeout', 'easeinout'].map((start) => start + family)),
]

export function curveNames(values: unknown): { own: string[]; builtin: string[] } {
  const own = ['beziers', 'springs'].flatMap((group) => Object.keys(Object(valueIn(values, ['animation', group]))))
  return { own, builtin: CURVES.filter((curve) => !own.includes(curve)) }
}

export const labelOfSection = ({ labelKey, label }: Section, t: (key: string) => string) => (labelKey ? t(labelKey) : label)
