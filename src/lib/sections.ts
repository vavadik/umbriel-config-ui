import type { ConfigState } from '@/bindings/ConfigState'
import type { ListEntry } from '@/bindings/ListEntry'
import type { Origin } from '@/bindings/Origin'
import type { SchemaOption } from '@/bindings/SchemaOption'
import { describe, humanize, type Description } from './descriptions'
import { ENTRY, isContainer, isSamePath, NAME, splitSchemaPath } from './schema-path'

export type ControlKind =
  | 'switch'
  | 'number'
  | 'menu'
  | 'text'
  | 'color'
  | 'path'
  | 'mode'
  | 'list'
  | 'checks'
  | 'point'
  | 'kind'
  | 'form'
  | 'name'
  | 'action'
  | 'chord'
  | 'toml'

export interface Setting {
  /** Real key names. In a list entry, the entry's position follows the list's name. */
  path: string[]
  schemaPath: string
  option: SchemaOption
  control: ControlKind
  description: Description
  /** Null when nothing is set. */
  value: unknown
  origin: Origin | null
  /** Changed for this session only, with `umbriel config set`. */
  overridden: boolean
  /** The running Umbriel doesn't know this setting yet. */
  needsRestart: boolean
  /** The keys a table may have, when the value can be a table or something simpler. */
  fields: Setting[]
  /** The path inside a list entry. */
  field: string[]
  /** Set when this belongs to a list entry from a config file. */
  entry: ListEntry | null
  /** Set when this belongs to an entry that isn't added yet. */
  draft: number | null
}

export interface Card {
  id: string
  path: string[]
  title: string | null
  schemaPath: string
  settings: Setting[]
  lists: EntryList[]
  /** Places where the user can add something with a name. */
  names: NameList[]
  /** Set when the card is a list entry from a config file. */
  entry: ListEntry | null
}

export interface EntryList {
  list: string[]
  schemaPath: string
  title: string
  /** One for each entry, in the order they apply. */
  cards: Card[]
}

/** A table whose keys the user chooses. */
export interface NameList {
  path: string[]
  /** Ends with `<name>`, or with one for each table that has to be named. */
  schemaPath: string
}

export interface Section {
  id: string
  /** Null for sections this version of the app doesn't know; use `label` then. */
  labelKey: string | null
  label: string
  cards: Card[]
  topLevel: string[]
}

const SECTIONS: Record<string, string[]> = {
  appearance: ['appearance'],
  colors: ['colors'],
  animation: ['animation'],
  effects: ['effects'],
  layout: ['layout'],
  workspaces: ['workspaces', 'workspace'],
  overview: ['overview'],
  displays: ['output'],
  input: ['input'],
  keybinds: ['keybinds', 'global_shortcuts'],
  window_rules: ['window_rule'],
  layer_rules: ['layer_rule'],
  scratchpads: ['scratchpad'],
  hot_corners: ['hot_corners', 'hot_edges'],
  capture: ['screenshot', 'screencast'],
  general: ['general'],
  advanced: ['drm', 'environment', 'events', 'security_context_rule'],
  files: ['include'],
}

export function buildSections(state: ConfigState, locale: string): Section[] {
  const schema = treeOf(state.schema.options)
  const known = new Set(Object.values(SECTIONS).flat())
  const sections = Object.entries(SECTIONS).map(([id, topLevel]) => ({ id, topLevel, labelKey: `sections.${id}` }))
  const unknown = [...schema.children.keys()]
    .filter((key) => !known.has(key))
    .map((key) => ({ id: key, topLevel: [key], labelKey: null }))
  // Files stays last.
  sections.splice(-1, 0, ...(unknown as never[]))

  return sections.map((section) => {
    const builder = new CardBuilder(state, locale, section.topLevel.length > 1)
    for (const key of section.topLevel) {
      const node = schema.children.get(key)
      if (node && section.id !== 'files') builder.addTopLevel(key, node)
    }
    return { ...section, label: humanize(section.id), cards: builder.cards.filter(hasContent) }
  })
}

const hasContent = (card: Card) => card.settings.length > 0 || card.lists.length > 0 || card.names.length > 0

/** The cards of a section with those of its list entries. */
export function allCards(section: Section): Card[] {
  return section.cards.flatMap((card) => [card, ...card.lists.flatMap((list) => list.cards)])
}

export function onlyChanged(sections: Section[]): Section[] {
  return sections.map((section) => ({
    ...section,
    cards: section.cards
      .map((card) => ({
        ...card,
        settings: card.settings.filter((setting) => setting.origin),
        // All of these are the user's own.
        lists: card.lists.filter((list) => list.cards.some((card) => card.entry)),
        names: [],
      }))
      .filter(hasContent),
  }))
}

/** Every field an entry can have, with its value or null. An entry that is just a value has one. */
export function entryFields(
  state: ConfigState,
  locale: string,
  { list, schemaPath }: Pick<EntryList, 'list' | 'schemaPath'>,
  owner: { value: unknown; index: string; entry?: ListEntry | null; draft?: number },
): Setting[] {
  const node = splitSchemaPath(schemaPath).reduce<Node | undefined>(
    (node, key) => node?.children.get(key),
    treeOf(state.schema.options),
  )
  const fields = schemaPath.endsWith(NAME) ? node : node?.children.get(ENTRY)
  if (!fields) return []
  const builder = new CardBuilder(state, locale, false)
  return builder.fieldsOf(fields, [...list, owner.index], owner.value, owner.entry ?? null, owner.draft ?? null)
}

interface Node {
  schemaPath: string
  option: SchemaOption | null
  children: Map<string, Node>
}

const trees = new WeakMap<SchemaOption[], Node>()

/** The same schema is used for many entries. */
function treeOf(options: SchemaOption[]): Node {
  const tree = trees.get(options) ?? schemaTree(options)
  trees.set(options, tree)
  return tree
}

function schemaTree(options: SchemaOption[]): Node {
  const root: Node = { schemaPath: '', option: null, children: new Map() }
  for (const option of options) {
    let node = root
    for (const key of splitSchemaPath(option.path)) {
      let child = node.children.get(key)
      if (!child) {
        const separator = !node.schemaPath || key === ENTRY ? '' : '.'
        child = { schemaPath: node.schemaPath + separator + key, option: null, children: new Map() }
        node.children.set(key, child)
      }
      node = child
    }
    node.option = option
  }
  return root
}

/** Where the walk through the schema currently is. */
interface Place {
  node: Node
  path: string[]
  /** Undefined when the running Umbriel didn't report the key at all. */
  value: unknown
  card: Card
  /** Names of the tables between the card and this key. */
  labels: string[]
}

class CardBuilder {
  readonly cards: Card[] = []

  constructor(
    private state: ConfigState,
    private locale: string,
    private named: boolean,
  ) {}

  addTopLevel(key: string, node: Node) {
    const title = this.named ? this.label(node) : null
    const card = this.addCard([key], title, node)
    this.walk({ node, path: [key], value: child(this.state.values, key), card, labels: [] })
  }

  private walk(place: Place) {
    const { node, path, value } = place
    // Keybinds have their own page.
    if (path[0] !== 'keybinds' && node.children.has(NAME)) {
      let last = node
      while (last.children.has(NAME)) last = last.children.get(NAME)!
      place.card.names.push({ path, schemaPath: last.schemaPath })
    }
    if (node.option?.type === 'array_of_tables') {
      this.addEntries(place)
    } else if ((!node.option || isContainer(node.option)) && node.children.size > 0) {
      // A group's main switch comes first.
      const children = [...node.children].sort(([a], [b]) => Number(b === 'enabled') - Number(a === 'enabled'))
      for (const [key, next] of children) {
        for (const name of key === NAME ? Object.keys(Object(value)) : [key]) {
          this.enter(place, next, name)
        }
      }
    } else if (node.option) {
      const isNamed = node.schemaPath.endsWith(NAME)
      place.card.settings.push({
        ...this.setting(place, node.option),
        origin: this.origin(path),
        overridden: this.state.overridden.some((other) => startsWith(other, path) || startsWith(path, other)),
        needsRestart: value === undefined && !node.schemaPath.includes(NAME),
        ...(isNamed && { description: { ...describe(node.schemaPath, this.locale), label: path.at(-1)! } }),
      })
    }
  }

  private enter(parent: Place, node: Node, key: string) {
    const path = [...parent.path, key]
    const place: Place = { ...parent, node, path, value: child(parent.value, key) }
    const isTable = (!node.option || isContainer(node.option)) && node.children.size > 0
    const isNamed = node.schemaPath.endsWith(NAME)
    if (isTable && (path.length === 2 || isNamed)) {
      const title = isNamed ? key : this.label(node)
      const isRoot = parent.card.title === null
      place.card = this.addCard(path, isRoot ? title : `${parent.card.title} / ${title}`, node)
      place.labels = []
    } else if (isTable) {
      place.labels = [...parent.labels, this.label(node)]
    }
    this.walk(place)
  }

  private addEntries({ node, path, value, card }: Place) {
    const fromFiles = this.state.tree?.entries.filter((entry) => isSamePath(entry.list, path)) ?? []
    const fromUmbriel = Array.isArray(value) ? value.map((item: unknown) => ({ item, entry: null })) : []
    const entries = fromFiles.length ? fromFiles.map((entry) => ({ item: entry.value, entry })) : fromUmbriel
    const list: EntryList = { list: path, schemaPath: node.schemaPath, title: this.label(node), cards: [] }
    card.lists.push(list)

    entries.forEach(({ item, entry }, index) => {
      const entryPath = [...path, String(index)]
      const all = entryFields(this.state, this.locale, list, { value: item, index: String(index), entry })
      list.cards.push({
        id: entryPath.join('.'),
        path: entryPath,
        title: entryTitle(item, index),
        schemaPath: node.schemaPath,
        // Only what is set, because an entry could have a hundred.
        settings: all.filter((setting) => setting.value !== null),
        lists: [],
        names: [],
        entry,
      })
    })
  }

  fieldsOf(node: Node, path: string[], value: unknown, entry: ListEntry | null, draft: number | null): Setting[] {
    if (node.option && !isContainer(node.option)) {
      const place = { node, path, value: value ?? undefined, labels: [] }
      return [{ ...this.setting(place, node.option), entry, draft }]
    }
    const walk = (node: Node, field: string[], value: unknown, labels: string[]): Setting[] =>
      [...node.children].flatMap(([key, next]) => {
        const place = { node: next, path: [...path, ...field, key], value: child(value, key), labels }
        if (next.option && !isContainer(next.option)) {
          return [{ ...this.setting(place, next.option), field: [...field, key], entry, draft }]
        }
        // The interface has its own place for conditions, so their names don't need to say it.
        const isMatch = field.length === 0 && key === 'match'
        return walk(next, [...field, key], place.value, isMatch ? labels : [...labels, this.label(next)])
      })
    return walk(node, [], value, [])
  }

  private setting({ node, path, value, labels }: Omit<Place, 'card'>, option: SchemaOption): Setting {
    const description = describe(node.schemaPath, this.locale)
    return {
      path,
      schemaPath: node.schemaPath,
      option,
      control: controlFor(option),
      description: { ...description, label: [...labels, description.label].join(' / ') },
      value: value ?? null,
      origin: null,
      overridden: false,
      needsRestart: false,
      field: [],
      entry: null,
      draft: null,
      fields: [...node.children]
        .filter(([, child]) => child.option)
        .map(([key, node]) => this.setting({ node, path: [...path, key], value: child(value, key), labels: [] }, node.option!)),
    }
  }

  private origin(path: string[]): Origin | null {
    const tree = this.state.tree
    // A value made of several keys, like a keybind, has an origin for each key.
    return tree?.origins.find((origin) => startsWith(origin.path, path)) ?? null
  }

  private label(node: Node): string {
    return describe(node.schemaPath, this.locale).label
  }

  private addCard(path: string[], title: string | null, node: Node): Card {
    const card: Card = { id: path.join('.'), path, title, schemaPath: node.schemaPath, settings: [], lists: [], names: [], entry: null }
    this.cards.push(card)
    return card
  }
}

export function controlFor({ path, type, values, format }: SchemaOption): ControlKind {
  switch (type) {
    case 'bool':
      return 'switch'
    case 'int':
    case 'float':
      return 'number'
    case 'enum':
      return 'menu'
    case 'string':
      if (format === 'path') return 'path'
      if (format === 'output_mode') return 'mode'
      if (format === 'action') return 'action'
      if (format === 'chord') return 'chord'
      if (format === 'curve' || format === 'effect') return 'name'
      return values ? 'menu' : 'text'
    case 'color':
      return 'color'
    case 'string_array':
    case 'float_array':
    case 'int_array':
      if (path === `output.${NAME}.position`) return 'point'
      // Four numbers mean nothing on their own; they get a curve editor later.
      if (format === 'bezier') return 'toml'
      return values ? 'checks' : 'list'
    case 'enum_or_array':
      return 'checks'
    case 'string_or_string_array':
      return 'list'
    case 'int_or_string':
    case 'int_or_string_array':
      return 'kind'
    case 'float_or_table':
    case 'string_or_table':
      return 'form'
    default:
      return 'toml'
  }
}

function entryTitle(entry: unknown, index: number): string {
  const name = child(entry, 'name')
  if (typeof name === 'string' && name) return name
  const conditions = Object.entries(Object(child(entry, 'match'))).flatMap(([key, value]) => {
    const values: unknown[] = Array.isArray(value) ? value : [value]
    return values.map((value) => (typeof value === 'string' ? value : `${key} = ${JSON.stringify(value)}`))
  })
  return conditions.join(', ') || `#${index + 1}`
}

/** Undefined means the key isn't there; anything inside a null is unset too. */
function child(value: unknown, key: string): unknown {
  if (value === null) return null
  if (typeof value !== 'object' || !Object.hasOwn(value, key)) return undefined
  return (value as Record<string, unknown>)[key]
}

function startsWith(path: string[], start: string[]): boolean {
  return start.every((key, index) => path[index] === key)
}
