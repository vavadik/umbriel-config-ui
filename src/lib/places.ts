import type { SchemaOption } from '@/bindings/SchemaOption'
import { describe, humanize } from './descriptions'
import { labelOfSection } from './names'
import { ENTRY, NAME } from './schema-path'
import type { Section } from './sections'

export interface Place {
  /** The id of the section, or the first key when no section has it. */
  section: string
  sectionLabel: string
  label: string
}

/** A readable name for any setting, also for one that isn't in the config yet. */
export function placeOf(
  path: string[],
  { options, sections, locale, t }: { options: SchemaOption[]; sections: Section[]; locale: string; t: (key: string) => string },
): Place {
  const known = prefixesOf(options)
  const section = sections.find(({ topLevel }) => topLevel.includes(path[0]!))
  const parts: string[] = []
  let schemaPath = ''
  for (const [index, key] of path.entries()) {
    const join = (last: string) => (index ? `${schemaPath}.${last}` : last)
    const isNamed = index > 0 && !known.has(join(key)) && known.has(join(NAME))
    schemaPath = join(isNamed ? NAME : key)
    // The section already says what a shortcut or a monitor is.
    const isPlain = index === 0 && path.length > 1 && (section?.topLevel.length === 1 || key === 'keybinds')
    if (!isPlain) parts.push(isNamed ? key : known.has(schemaPath) ? describe(schemaPath, locale).label : humanize(key))
  }
  return {
    section: section?.id ?? path[0]!,
    sectionLabel: section ? labelOfSection(section, t) : humanize(path[0]!),
    label: parts.join(' › '),
  }
}

const cache = new WeakMap<SchemaOption[], Set<string>>()

/** Every table and setting there is. */
function prefixesOf(options: SchemaOption[]): Set<string> {
  let known = cache.get(options)
  if (!known) {
    known = new Set()
    for (const { path } of options) {
      if (path.includes(ENTRY)) continue
      const keys = path.split('.')
      keys.forEach((_, index) => known!.add(keys.slice(0, index + 1).join('.')))
    }
    cache.set(options, known)
  }
  return known
}
