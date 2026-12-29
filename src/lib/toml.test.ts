import { formatToml } from '@/lib/toml'

test('writes values as one line of TOML', () => {
  expect(formatToml(['a "b"', 1, true])).toBe('["a \\"b\\"", 1, true]')
  expect(formatToml({ 'a b': 1, plain_key: [0.8999999761581421] })).toBe('{ "a b" = 1, plain_key = [0.9] }')
  expect([formatToml([]), formatToml({}), formatToml('x'), formatToml(null)]).toEqual(['[]', '{}', '"x"', ''])
})
