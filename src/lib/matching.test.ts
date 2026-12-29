import type { Display } from '@/bindings/Display'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { countMatches, exactPattern, hasConditions, isPattern } from '@/lib/matching'
import { makeWindow } from '@/test/windows'

const windows = [
  makeWindow({ app_id: 'browser', title: 'News - Browser', output: 'DP-1', focused: true }),
  makeWindow({ app_id: 'browser', title: 'Mail', output: 'DP-2', floating: true }),
  makeWindow({ app_id: 'Terminal', title: '~', output: 'DP-2', maximized_to_edges: true, dialog: true }),
]
const displays: Display[] = [
  { name: 'DP-1', config_name: null, description: 'Acme Wide 27 Unknown', modes: [] },
  { name: 'DP-2', config_name: null, description: '', modes: [] },
]
const count = (match: JsonValue) => countMatches(match, windows, displays)
const exact = (windows: number) => ({ windows, exact: true })

test('patterns are found anywhere, and case matters', () => {
  expect(count({ app_id: 'brow' })).toEqual(exact(2))
  expect(count({ app_id: 'Brow' })).toEqual(exact(0))
  expect(count({ app_id: '^browser$', title: '^Mail$' })).toEqual(exact(1))
  expect(count({ app_id: ['^Term', '^brow'] })).toEqual(exact(3))
})

test('no conditions match every window', () => {
  expect(count({})).toEqual(exact(3))
  expect(count({ app_id: [] })).toEqual(exact(3))
  expect(count({ app_id: ['', 'x'] })).toEqual(exact(3))
  expect(count(null)).toEqual(exact(3))
})

test('an output matches by its connector or by what it is', () => {
  expect(count({ output: '^DP-1$' })).toEqual(exact(1))
  expect(count({ output: '^Acme' })).toEqual(exact(1))
  expect(count({ output: '^$' })).toEqual(exact(0))
})

test('states match in both directions', () => {
  expect(count({ is_floating: true })).toEqual(exact(1))
  expect(count({ is_floating: false })).toEqual(exact(2))
  expect(count({ is_maximized: true })).toEqual(exact(1))
  expect(count({ is_focused: true, content_type: 'none' })).toEqual(exact(1))
  expect(count({ is_dialog: true })).toEqual(exact(1))
})

test('says when Umbriel knows more than the window list', () => {
  expect(count({ app_id: 'browser', is_alone: true })).toEqual({ windows: 2, exact: false })
  expect(count({ workspace: 2 })).toEqual({ windows: 3, exact: false })
  expect(count({ brand_new: 1 })).toEqual({ windows: 3, exact: false })
})

test('a bad pattern has no count', () => {
  expect(count({ app_id: '[' })).toBeNull()
  expect(isPattern('[')).toBe(false)
  expect(isPattern('^a.*$')).toBe(true)
})

test('an exact pattern matches only that text', () => {
  expect(exactPattern('a.b+(c)')).toBe('^a\\.b\\+\\(c\\)$')
  expect(new RegExp(exactPattern('org.a[1]')).test('org.a[1]')).toBe(true)
})

test('knows when nothing limits a rule', () => {
  expect(hasConditions({ match: { app_id: 'a' } })).toBe(true)
  expect(hasConditions({ match: { is_floating: false } })).toBe(true)
  for (const match of [{}, { app_id: [] }, { app_id: '' }, { app_id: ['a', ''] }]) expect(hasConditions({ match })).toBe(false)
  expect(hasConditions({ opacity: 1 })).toBe(false)
})
