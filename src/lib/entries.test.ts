import type { ListEntry } from '@/bindings/ListEntry'
import { missing, placeFor, LIST_KINDS } from '@/lib/entries'
import { makeEntries, MAIN, makeFile, NOCTALIA, RULES } from '@/test/app'
import { schema } from '@/test/state'

const files = [RULES, NOCTALIA, MAIN].map(makeFile)
const entries = (...paths: string[]): ListEntry[] => makeEntries(['window_rule'], paths.map((file, at) => [file, { at }]))

test('every list of the schema is known', () => {
  const lists = schema.options.filter((option) => option.type === 'array_of_tables').map((option) => option.path)
  expect(lists.filter((list) => !(list in LIST_KINDS))).toEqual([])
})

test('says which fields an entry still needs', () => {
  expect(missing(LIST_KINDS.scratchpad!, {})).toEqual(['name'])
  expect(missing(LIST_KINDS.scratchpad!, { name: ' ' })).toEqual(['name'])
  expect(missing(LIST_KINDS.scratchpad!, { name: 'a' })).toEqual([])
  expect(missing(LIST_KINDS.workspace!, {})).toEqual(['name'])
  expect(missing(LIST_KINDS.workspace!, { index: 3 })).toEqual([])
  expect(missing(LIST_KINDS.security_context_rule!, { allow_globals: [] })).toEqual(['allow_globals'])
  expect(missing(LIST_KINDS.window_rule!, {})).toEqual([])
})

test('a moved entry stays in its file when it can', () => {
  const all = entries(RULES, RULES, MAIN, MAIN)
  expect(placeFor(all, files, 0, 1)).toEqual({ beside: all[1], below: true })
  // Between the two files.
  expect(placeFor(all, files, 0, 1)!.beside.file).toBe(RULES)
  expect(placeFor(all, files, 3, 2)).toEqual({ beside: all[2], below: false })
  expect(placeFor(all, files, 0, 2)).toEqual({ beside: all[2], below: true })
})

test('a moved entry never goes into a file the app may not change', () => {
  const all = entries(RULES, NOCTALIA, MAIN)
  expect(placeFor(all, files, 2, 1)).toEqual({ beside: all[0], below: true })
  const last = entries(NOCTALIA, NOCTALIA, MAIN)
  expect(placeFor(last, files, 2, 1)).toBeNull()
  expect(placeFor(last, files, 1, 0)).toBeNull()
  const inline = [{ ...all[0]!, inline: true }, all[2]!]
  expect(placeFor(inline, files, 1, 0)).toBeNull()
})
