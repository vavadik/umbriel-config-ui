import type { ConfigState } from '@/bindings/ConfigState'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { isContainer } from '@/lib/schema-path'
import type { SchemaOption } from '@/bindings/SchemaOption'
import { allCards, buildSections, controlFor, onlyChanged, type Section } from '@/lib/sections'
import { defaultValues, makeOption, makeState, makeTree, schema, setValue } from '@/test/state'

const file = '/home/me/.config/umbriel/a.toml'

function section(state: ConfigState, id: string): Section {
  return buildSections(state, 'en').find((section) => section.id === id)!
}

function withOption(option: { path: string; type: string }, value?: JsonValue) {
  const options = [...schema.options, makeOption(option)]
  const values = defaultValues()
  if (value !== undefined) setValue(values, option.path.split('.'), value)
  return makeState({ schema: { ...schema, options }, values })
}

test('every schema option is shown or reachable', () => {
  // One entry in every map, and one entry with every field in every list.
  const values = defaultValues()
  const entries: Record<string, JsonValue> = {}
  const mixed = schema.options.filter((o) => !isContainer(o)).map((o) => `${o.path}.`)
  const leaves = schema.options.filter((o) => {
    const insideAnother = mixed.some((path) => o.path.startsWith(path)) || o.path.includes('passes[]')
    return !isContainer(o) && o.type !== 'array_of_tables' && !insideAnother && !o.path.startsWith('include')
  })
  for (const option of leaves) {
    const [list, field] = option.path.split('[].')
    if (field) setValue((entries[list!] ??= {}) as never, field.split('.'), 1)
    else if (option.path.includes('<')) setValue(values, option.path.replaceAll('<name>', 'x').split('.'), 1)
  }
  const tree = makeTree({
    entries: Object.entries(entries).map(([list, value], index) => ({
      list: list.split('.'),
      file,
      index,
      line: 1,
      value,
      inline: false,
    })),
  })

  const shown = buildSections(makeState({ values, tree }), 'en')
    .flatMap(allCards)
    .flatMap((card) => card.settings)
    .map((setting) => setting.schemaPath)
  expect(leaves.map((o) => o.path).filter((path) => !shown.includes(path))).toEqual([])
  expect(new Set(shown).size).toBe(shown.length)
})

test('sections appear in the spec order', () => {
  expect(buildSections(makeState(), 'en').map((section) => section.id)).toEqual([
    'appearance', 'colors', 'animation', 'effects', 'layout', 'workspaces', 'overview', 'displays', 'input',
    'keybinds', 'window_rules', 'layer_rules', 'scratchpads', 'hot_corners', 'capture', 'general', 'advanced', 'files',
  ])
})

test('screen edges are on the page of the corners', () => {
  const sections = buildSections(makeState(), 'en')
  expect(sections.find(({ id }) => id === 'hot_corners')!.topLevel).toEqual(['hot_corners', 'hot_edges'])
  expect(sections.some(({ id }) => id === 'hot_edges')).toBe(false)
})

test('an unknown top-level key gets its own section', () => {
  const sections = buildSections(withOption({ path: 'teleport.enabled', type: 'bool' }, true), 'en')
  expect(sections.at(-2)).toMatchObject({ id: 'teleport', label: 'Teleport', labelKey: null })
  expect(sections.at(-2)!.cards[0]!.settings[0]!.description.label).toBe('Enabled')
  expect(sections.at(-1)!.id).toBe('files')
})

test('an unknown type is shown as raw', () => {
  const setting = section(withOption({ path: 'general.spin', type: 'quaternion' }, [1, 2]), 'general')
    .cards[0]!.settings.find((s) => s.schemaPath === 'general.spin')!
  expect(setting).toMatchObject({ control: 'toml', value: [1, 2], needsRestart: false })
})

test('controls follow the schema type', () => {
  const settings = buildSections(makeState(), 'en').flatMap((s) => s.cards).flatMap((c) => c.settings)
  const control = (path: string) => settings.find((s) => s.schemaPath === path)!.control
  expect(control('general.xwayland')).toBe('switch')
  expect(control('appearance.border_width')).toBe('number')
  expect(control('appearance.corner_shape')).toBe('menu')
  expect(control('input.mouse.accel_profile')).toBe('menu')
  expect(control('appearance.title_bar.font')).toBe('text')
  expect(control('colors.background')).toBe('color')
  expect(control('appearance.title_bar.buttons')).toBe('checks')
  expect(control('general.autostart')).toBe('list')
  expect(control('layout.new_exits_fullscreen')).toBe('checks')
  expect(control('input.mouse.scroll_factor')).toBe('form')
})

test('nothing is written as TOML', () => {
  const isGroup = (option: SchemaOption) => isContainer(option) || option.type === 'array_of_tables'
  const toml = schema.options.filter((option) => !isGroup(option) && controlFor(option) === 'toml')
  expect(toml.map((option) => option.path)).toEqual([])
})

test('second-level tables become cards', () => {
  const cards = section(makeState(), 'appearance').cards
  expect(cards.map((card) => card.title)).toEqual([null, 'Blur', 'Shadow', 'Tab bar', 'Title bar'])
  expect(cards[0]!.settings.map((s) => s.schemaPath)).toContain('appearance.border_width')
})

test('a section made of several top-level keys names each of them', () => {
  expect(section(makeState(), 'capture').cards.map((card) => card.title)).toEqual(['Screenshot', 'Screencast'])
})

test('each monitor is one card', () => {
  const values = { ...defaultValues(), output: { 'Dell U27.5 X': { scale: 1 } } }
  const path = ['output', 'Dell U27.5 X', 'scale']
  const tree = makeTree({ origins: [{ path, file, line: 7, also_in: [] }] })
  const cards = section(makeState({ values, tree }), 'displays').cards.filter((card) => card.settings.length)
  expect(cards.map((card) => card.title)).toEqual(['Dell U27.5 X'])
  const scale = cards[0]!.settings.find((s) => s.schemaPath === 'output.<name>.scale')!
  expect(scale).toMatchObject({ value: 1, needsRestart: false, origin: { line: 7 } })
  expect(cards[0]!.settings.find((s) => s.schemaPath === 'output.<name>.hdr')!.needsRestart).toBe(false)
})

test('keybinds are rows named by their keys', () => {
  const values = { ...defaultValues(), keybinds: { 'Mod+T': { action: 'spawn term', repeat: true } } }
  const tree = makeTree({ origins: [{ path: ['keybinds', 'Mod+T', 'action'], file, line: 3, also_in: [] }] })
  const cards = section(makeState({ values, tree }), 'keybinds').cards.filter((card) => card.settings.length)
  expect(cards).toHaveLength(1)
  expect(cards[0]!.settings).toHaveLength(1)
  expect(cards[0]!.settings[0]).toMatchObject({
    control: 'form',
    description: { label: 'Mod+T' },
    origin: { line: 3 },
  })
})

test('list entries are cards in merge order', () => {
  const entry = (value: JsonValue, line: number) => ({ list: ['window_rule'], index: 0, inline: false, file, line, value })
  const tree = makeTree({
    entries: [
      entry({ name: 'Terminals', match: { app_id: 'kitty' }, blur: true }, 1),
      entry({ match: { app_id: ['^a$', '^b$'], is_floating: true } }, 5),
      entry({ blur: false }, 9),
    ],
  })
  const { cards } = section(makeState({ tree }), 'window_rules').cards[0]!.lists[0]!
  expect(cards.map((card) => card.title)).toEqual(['Terminals', '^a$, ^b$, is_floating = true', '#3'])
  expect(cards[1]!.entry!.line).toBe(5)
  expect(cards[2]!.settings.map((s) => [s.schemaPath, s.value])).toEqual([['window_rule[].blur', false]])
})

test('list entries come from Umbriel when no file has any', () => {
  const values = { ...defaultValues(), scratchpad: [{ name: 'default', layout: null }] }
  for (const tree of [null, makeTree()]) {
    const { cards } = section(makeState({ values, tree }), 'scratchpads').cards[0]!.lists[0]!
    expect(cards.map((card) => [card.title, card.entry, card.settings.length])).toEqual([['default', null, 1]])
  }
})

test('deeper keys get joined labels', () => {
  const labels = section(makeState(), 'layout').cards.flatMap((c) => c.settings).map((s) => s.description.label)
  expect(labels.some((label) => label.startsWith('Drop zone actions / '))).toBe(true)
})

test('an environment variable keeps its name and needs a restart', () => {
  const values = setValue(defaultValues(), ['environment', 'LANG'], 'de')
  const settings = buildSections(makeState({ values }), 'en').flatMap(allCards).flatMap((card) => card.settings)
  const variable = settings.find((setting) => setting.path[0] === 'environment')!
  expect(variable.description).toMatchObject({ label: 'LANG', restart: true })
})

test('a key missing from the dump needs a restart', () => {
  const setting = section(withOption({ path: 'general.brand_new', type: 'bool' }), 'general')
    .cards[0]!.settings.find((s) => s.schemaPath === 'general.brand_new')!
  expect(setting.needsRestart).toBe(true)
})

test('an unset option, map or list is empty, not "needs restart"', () => {
  const sections = buildSections(makeState(), 'en')
  const settings = sections.flatMap((s) => s.cards).flatMap((c) => c.settings)
  expect(settings.filter((s) => s.needsRestart)).toEqual([])
  expect(settings.some((s) => s.schemaPath.startsWith('environment'))).toBe(false)
})

test('a session override marks the setting', () => {
  const settings = section(makeState({ overridden: [['general', 'xwayland']] }), 'general').cards[0]!.settings
  expect(settings.filter((s) => s.overridden).map((s) => s.schemaPath)).toEqual(['general.xwayland'])
})

test('onlyChanged keeps settings with an origin, and all list entries', () => {
  const tree = makeTree({
    origins: [{ path: ['appearance', 'border_width'], file, line: 1, also_in: [] }],
    entries: [{ list: ['window_rule'], index: 0, inline: false, file, line: 2, value: { blur: true } }],
  })
  const changed = onlyChanged(buildSections(makeState({ tree }), 'en'))
  const shown = changed.filter((s) => s.cards.length).map((s) => [s.id, allCards(s).flatMap((c) => c.settings).length])
  expect(shown).toEqual([['appearance', 1], ['window_rules', 1]])
})

test('the main switch of a group comes first', () => {
  const blur = section(makeState(), 'appearance').cards.find((card) => card.title === 'Blur')!
  expect(blur.settings[0]!.schemaPath).toBe('appearance.blur.enabled')
})
