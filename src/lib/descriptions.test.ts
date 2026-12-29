import { describe as describeSetting, humanize } from '@/lib/descriptions'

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
