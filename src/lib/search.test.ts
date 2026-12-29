import { searchSettings } from '@/lib/search'
import { buildSections } from '@/lib/sections'
import { makeState } from '@/test/state'

const sections = buildSections(makeState(), 'en')
const find = (query: string) => searchSettings(sections, query).flatMap((r) => r.settings).map((s) => s.schemaPath)

test('finds a setting by part of its name', () => {
  expect(find('border')).toContain('appearance.border_width')
})

test('finds all words in any order, ignoring case', () => {
  expect(find('corner radius')).toContain('appearance.corner_radius')
  expect(find('Radius  CORNER')).toContain('appearance.corner_radius')
  expect(find('corner nonsense')).toEqual([])
})

test('finds a setting by its description', () => {
  expect(find('inner logical pixels')).toContain('appearance.border_width')
})

test('finds a setting by its TOML path', () => {
  expect(find('layout.gap')).toContain('layout.gap')
})

test('an empty query finds nothing', () => {
  expect(searchSettings(sections, '  ')).toEqual([])
})
