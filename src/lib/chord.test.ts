import { isLoneModifier, isWheel, parseChord, sameChord, writeChord } from '@/lib/chord'

test.each([
  ['Ctrl+K', 'control+k'],
  ['Super+A', 'Logo+A'],
  ['Super+A', 'Win+A'],
  ['Mod+A', 'Super+A'],
  ['Mod', 'Super'],
  ['Shift+Ctrl+A', 'Ctrl+Shift+a'],
  ['Mod+Super+A', 'Mod+A'],
  ['submap[resize],Alt+K', 'submap[resize]Alt+K'],
])('%s and %s are the same', (a, b) => expect(sameChord(a, b, 'Super')).toBe(true))

test.each([
  ['Alt+K', 'submap[resize],Alt+K'],
  ['Alt+K', 'Alt+J'],
  ['Alt+K', 'Alt+Shift+K'],
  ['submap[a],K', 'submap[A],K'],
])('%s and %s are different', (a, b) => expect(sameChord(a, b, 'Super')).toBe(false))

test('Mod is the key from the settings', () => {
  expect(sameChord('Mod+A', 'Alt+A', 'Alt')).toBe(true)
  expect(sameChord('Mod+A', 'Super+A', 'Alt')).toBe(false)
})

test.each(['', 'Mod++', 'MouseBack', 'WheelUp', '+K', 'Foo+K', 'submap[],K', 'submap[a],', 'submap[a', 'Mod+K L', 'Ctrl+Super'])(
  '"%s" is not a shortcut',
  (text) => expect(parseChord(text)).toBeNull(),
)

test('writes chords one way', () => {
  const written = (text: string, modKey = 'Super') => writeChord(parseChord(text)!, modKey)
  expect(written('Super+K')).toBe('Mod+K')
  expect(written('Super+K', 'Alt')).toBe('Super+K')
  expect(written('shift+alt+control+mod+k')).toBe('Mod+Ctrl+Alt+Shift+k')
  expect(written('Super')).toBe('Mod')
  expect(written('submap[resize]Shift+Super+K')).toBe('submap[resize],Mod+Shift+K')
  expect(written('Super+MouseBack')).toBe('Mod+MouseBack')
})

test('knows wheels and lone modifiers', () => {
  expect(isWheel(parseChord('Mod+wheelup')!)).toBe(true)
  expect(isWheel(parseChord('Mod+Up')!)).toBe(false)
  expect(isLoneModifier(parseChord('Mod')!)).toBe(true)
  expect(isLoneModifier(parseChord('Mod+K')!)).toBe(false)
})
