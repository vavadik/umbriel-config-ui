import { buildSections } from '@/lib/sections'
import { usesOf } from '@/lib/uses'
import { defaultValues, makeState, makeTree, setValue } from '@/test/state'
import { makeEntries, MAIN } from '@/test/app'

const values = defaultValues()
setValue(values, ['animation', 'curve'], 'mine')
setValue(values, ['animation', 'border', 'curve'], 'mine')
setValue(values, ['effects', 'border'], 'glow')
setValue(values, ['effects', 'pool', 'some', 'choose'], ['glow', 'other'])
setValue(values, ['effects', 'pool', 'some', 'kind'], 'border')
setValue(values, ['environment', 'X'], 'glow')
setValue(values, ['keybinds', 'Mod+A'], 'effect-border-set glow')
setValue(values, ['keybinds', 'Mod+B'], { action: 'effect-border-set glow --window 1' })
setValue(values, ['keybinds', 'Mod+C'], 'spawn glow')
const entries = makeEntries(['window_rule'], [[MAIN, { name: 'One', border_effect: 'glow' }], [MAIN, { border_effect: 'x' }]])
const sections = buildSections(makeState({ values, tree: makeTree({ entries }) }), 'en')
const paths = (kind: 'curve' | 'effect', name: string) =>
  usesOf(kind, name, sections).map(({ setting }) => setting.path.join('.'))

test('finds every place that names a curve', () => {
  expect(paths('curve', 'mine')).toEqual(['animation.curve', 'animation.border.curve'])
  expect(paths('curve', 'glow')).toEqual([])
})

test('finds effects in settings, pools, rules and actions', () => {
  expect(paths('effect', 'glow').sort()).toEqual([
    'effects.border', 'effects.pool.some.choose', 'keybinds.Mod+A', 'keybinds.Mod+B', 'window_rule.0.border_effect',
  ])
})
