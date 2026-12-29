import type { ActionInfo } from '@/bindings/ActionInfo'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { groupsOf, isComplete, keybindsOf, spellingFor, takenBy, withField } from '@/lib/keybinds'
import { makeFile, MAIN, RULES } from '@/test/app'
import { makeState, makeTree } from '@/test/state'

function state(keybinds: [chord: string, value: JsonValue, file?: string][]) {
  const origins = keybinds.map(([chord, , file]) => ({ path: ['keybinds', chord], file: file ?? MAIN, line: 1, also_in: [] }))
  const values = { keybinds: Object.fromEntries(keybinds), general: { mod_key: null } }
  // RULES is read first.
  return makeState({ values, tree: makeTree({ files: [RULES, MAIN].map(makeFile), origins }) })
}

const action = (name: string, group: string): ActionInfo => ({ name, group, arguments: '', description: name })
const clashes = (...args: Parameters<typeof state>) => Object.fromEntries(keybindsOf(state(...args)).map(({ chord, clash }) => [chord, clash]))

test('of two spellings, the one in the later file works', () => {
  expect(clashes([['Ctrl+B', 'a', MAIN], ['Control+B', 'b', RULES]])).toEqual({
    'Ctrl+B': { with: 'Control+B', wins: true },
    'Control+B': { with: 'Ctrl+B', wins: false },
  })
  expect(clashes([['Ctrl+B', 'a', RULES], ['Control+B', 'b', MAIN]])['Control+B']!.wins).toBe(true)
})

test('in one file, the one later in the alphabet works', () => {
  expect(clashes([['Ctrl+B', 'a'], ['Control+B', 'b']])).toEqual({
    'Ctrl+B': { with: 'Control+B', wins: true },
    'Control+B': { with: 'Ctrl+B', wins: false },
  })
})

test('unbind turns off what came before it, in any spelling', () => {
  expect(clashes([['Ctrl+B', 'a', RULES], ['Control+B', 'unbind', MAIN]])).toEqual({
    'Ctrl+B': { with: 'Control+B', wins: false },
    'Control+B': undefined,
  })
  expect(clashes([['Ctrl+B', 'a', MAIN], ['Control+B', 'unbind', RULES]])).toEqual({ 'Ctrl+B': undefined, 'Control+B': undefined })
})

test('groups follow the action list, then other, submaps and what is off', () => {
  const keybinds = keybindsOf(
    state([
      ['Mod+1', 'nonsense'],
      ['Mod+2', 'overview-toggle'],
      ['Mod+10', 'spawn b'],
      ['Mod+3', { action: 'spawn a' }],
      ['Mod+4', { release: 'overview-toggle' }],
      ['submap[resize],H', 'overview-toggle'],
      ['submap[resize],J', 'unbind'],
    ]),
  )
  const groups = groupsOf(keybinds, [action('spawn', 'Apps'), action('window-close', 'Windows'), action('overview-toggle', 'Overview')])
  expect(groups.map(({ kind, name, keybinds }) => [kind, name, keybinds.map(({ chord }) => chord)])).toEqual([
    ['action', 'Apps', ['Mod+3', 'Mod+10']],
    ['action', 'Overview', ['Mod+2', 'Mod+4']],
    ['other', '', ['Mod+1']],
    ['submap', 'resize', ['submap[resize],H']],
    ['off', '', ['submap[resize],J']],
  ])
})

test('keys are taken in any spelling, unless they are only turned off', () => {
  const keybinds = keybindsOf(state([['Mod+K', 'a'], ['Super+J', 'unbind']]))
  expect(takenBy(keybinds, 'super+k', 'Super')?.chord).toBe('Mod+K')
  expect(takenBy(keybinds, 'super+k', 'Super', 'Mod+K')).toBeUndefined()
  expect(takenBy(keybinds, 'Mod+J', 'Super')).toBeUndefined()
  expect(spellingFor(keybinds, 'Mod+J', 'Super')).toBe('Super+J')
  expect(spellingFor(keybinds, 'Mod+L', 'Super')).toBe('Mod+L')
})

test('a keybind is a table only while an option is set', () => {
  const table = withField('spawn x', 'repeat', false, true)
  expect(table).toEqual({ action: 'spawn x', repeat: false })
  expect(withField(table, 'repeat', true, true)).toBe('spawn x')
  expect(withField({}, 'action', 'spawn x', null)).toBe('spawn x')
  expect(withField('spawn x', 'submap', '', '')).toBe('spawn x')
  expect(withField('spawn x', 'action', null, null)).toEqual({})
  expect(([{}, { repeat: false }, 'a', { release: 'a' }] as JsonValue[]).map(isComplete)).toEqual([false, false, true, true])
})
