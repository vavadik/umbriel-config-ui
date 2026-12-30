import { describe as describeSetting, humanize } from '@/lib/descriptions'
import { describedPaths, isContainer, NAME } from '@/lib/schema-path'
import { allCards, buildSections } from '@/lib/sections'
import { makeState, schema } from '@/test/state'
import { parse } from 'smol-toml'
import text from '../../descriptions/en.toml?raw'

const entries = parse(text) as Record<string, { label?: string; description?: string; unit?: string }>
/** Parts of the config that nobody has described yet. */
const NOT_YET = [
  'animation', 'appearance', 'colors', 'effects', 'layout', 'workspaces', 'workspace', 'overview', 'scratchpad',
  'hot_corners', 'hot_edges', 'input', 'output', 'window_rule', 'layer_rule', 'security_context_rule', 'screenshot',
  'screencast', 'drm', 'environment', 'events', 'global_shortcuts', 'include',
]

test('reads label, help and unit', () => {
  expect(describeSetting('appearance.border_width', 'en')).toEqual({
    label: 'Border width',
    description: 'Inner border width in logical pixels',
    unit: 'px',
    restart: false,
  })
})

test('knows which settings need a restart', () => {
  expect(describeSetting('general.xwayland', 'en').restart).toBe(true)
})

test('an undescribed setting gets a label from its key', () => {
  expect(describeSetting('foo.new_thing', 'en')).toEqual({
    label: 'New thing',
    description: null,
    unit: null,
    restart: false,
  })
  expect(humanize('window_rule[]')).toBe('Window rule')
})

test('layout settings of a workspace share the general description', () => {
  expect(describeSetting('workspace[].layout.gap', 'en')).toEqual(describeSetting('layout.gap', 'en'))
  expect(describeSetting('output.<name>.layout.gap', 'en')).toEqual(describeSetting('layout.gap', 'en'))
})

test('a language without a description falls back to English', () => {
  expect(describeSetting('appearance.border_width', 'xx')).toEqual(describeSetting('appearance.border_width', 'en'))
})

test.each([
  ['output.<name>.layout.gap', ['layout.gap']],
  ['window_rule[].animation.windows_in.curve', ['animation.windows_in.curve', 'animation.*.curve']],
  ['animation.windows_in.duration_ms', ['animation.*.duration_ms']],
  ['animation.beziers.<name>', []],
  ['hot_edges.left.action', ['hot_edges.*.action']],
  ['hot_corners.top_left.enabled', ['hot_corners.*.enabled']],
  ['input.device[].tap', ['input.touchpad.tap', 'input.mouse.tap', 'input.keyboard.tap']],
  ['layout.gap', []],
])('%s can use the description of another setting', (path, others) => {
  expect(describedPaths(path)).toEqual([path, ...others])
})

test('every setting has a description', () => {
  const needed = schema.options.filter((option) => !isContainer(option) && !option.path.endsWith(NAME))
  const missing = needed.map(({ path }) => path).filter((path) => {
    const entry = describedPaths(path).map((path) => entries[path]).find(Boolean)
    return !NOT_YET.includes(path.split(/[.[]/)[0]!) && !(entry?.label && entry.description)
  })
  expect(missing).toEqual([])
})

test('names and help are short and look alike', () => {
  for (const [path, { label = '', description = '' }] of Object.entries(entries)) {
    expect(label, path).toMatch(/^[^a-z].*[^:.\s]$/)
    expect(label.length, path).toBeLessThanOrEqual(40)
    expect(description.length, `${path}: ${description}`).toBeLessThanOrEqual(160)
    expect(description, path).not.toMatch(/\.$|\s$|\u2014|\s\s/)
  }
})

test('settings next to each other have different names', () => {
  const cards = buildSections(makeState(), 'en').flatMap(allCards)
  for (const card of cards) {
    const labels = card.settings.map((setting) => setting.description.label)
    const twice = labels.filter((label, index) => labels.indexOf(label) !== index)
    expect(twice, card.path.join('.')).toEqual([])
  }
})
