import { curveNames, effectKind, effectNames } from '@/lib/names'

const values = {
  animation: { beziers: { mine: [0, 0, 1, 1] }, springs: { jump: {} } },
  effects: { preset: { a: { kind: 'border' }, b: { kind: 'window' }, c: { kind: 'animation' } }, pool: { p: { kind: 'border' } } },
}

test('knows which kind of effect a field takes', () => {
  const kinds = {
    'animation.border.effect': 'animation',
    'effects.border': 'border',
    'effects.screen_cast': 'screen',
    'effects.cursor': 'cursor',
    'effects.preset.<name>.overlay': 'window',
    'window_rule[].window_effect': 'window',
    'window_rule[].backdrop_effect': 'backdrop',
    'output.<name>.screen_cast_effect': 'screen',
  }
  for (const [path, kind] of Object.entries(kinds)) expect(effectKind(path)).toBe(kind)
})

test('offers only effects that fit, and pools where they are allowed', () => {
  expect(effectNames('effects.border', values)).toEqual(['a', 'p'])
  expect(effectNames('window_rule[].window_effect', values)).toEqual(['b'])
  expect(effectNames('animation.border.effect', values)).toEqual(['c'])
  expect(effectNames('effects.border', {})).toEqual([])
})

test('offers own curves before the built-in ones', () => {
  expect(curveNames(values).own).toEqual(['mine', 'jump'])
  expect(curveNames(values).builtin).toContain('easeout')
})
