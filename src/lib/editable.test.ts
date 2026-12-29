import { blockedReason } from '@/lib/editable'
import { NAME } from '@/lib/schema-path'
import { buildSections, type Setting } from '@/lib/sections'
import { makeState, makeTree } from '@/test/state'

const state = makeState()
const settings = buildSections(state, 'en').flatMap(({ cards }) => cards.flatMap((card) => card.settings))
const setting = (change: Partial<Setting> = {}) => ({ ...settings.find(({ path }) => path.join('.') === 'appearance.border_width')!, ...change })
const file = '/c/general.toml'
const origin = (path: string[]) => ({ path, file, line: 1, also_in: [] })
const readOnly = (read_only: 'noctalia' | 'permission') =>
  makeState({ tree: makeTree({ files: [{ path: file, owner: 'user', optional: false, exists: true, read_only }] }) })

test('says why a setting is blocked', () => {
  const path = ['appearance', 'border_width']
  expect(blockedReason(setting(), state)).toBeNull()
  expect(blockedReason(setting(), makeState({ can_save: false }))).toBe('saving_off')
  expect(blockedReason(setting({ origin: origin(path) }), readOnly('noctalia'))).toBe('noctalia')
  expect(blockedReason(setting({ origin: origin(path) }), readOnly('permission'))).toBe('permission')
  expect(blockedReason(setting({ needsRestart: true }), state)).toBe('needs_restart')
  expect(blockedReason(setting(), makeState({ tree: makeTree({ origins: [origin(['appearance'])] }) }))).toBe('parent')
  for (const [path, schemaPath] of [
    [['window_rule', '0', 'blur'], 'window_rule[].blur'],
    [['keybinds', 'Mod+T'], `keybinds.${NAME}`],
    [['environment', 'A'], `environment.${NAME}`],
    [['output', 'DP-1', 'scale'], `output.${NAME}.scale`],
  ] as const) {
    expect(blockedReason(setting({ path: [...path], schemaPath }), state), schemaPath).toBe('later')
  }
  const vrr = setting({ path: ['output', 'DP-1', 'vrr'], schemaPath: `output.${NAME}.vrr` })
  expect(blockedReason(vrr, state)).toBeNull()
})

test('every plain setting of Umbriel can be changed', () => {
  const plain = settings.filter(({ schemaPath }) => !/[[<]/.test(schemaPath))
  expect(plain.length).toBeGreaterThan(200)
  const blocked = plain.filter((setting) => blockedReason(setting, state)).map(({ schemaPath }) => schemaPath)
  // Lists of groups that have no entries yet.
  expect(blocked.filter((path) => state.schema.options.find((option) => option.path === path)?.type !== 'array_of_tables')).toEqual([])
})
