import type { JsonValue } from '@/bindings/serde_json/JsonValue'

type Table = Record<string, JsonValue>

const isTable = (value: JsonValue | undefined): value is Table =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/** A copy with this value at the path. Makes the tables on the way. */
export function setIn(value: JsonValue, path: string[], next: JsonValue): JsonValue {
  const [key, ...rest] = path
  if (key === undefined) return next
  const table = isTable(value) ? value : {}
  return { ...table, [key]: setIn(table[key] ?? {}, rest, next) }
}

/** A copy without the value at the path, and without tables that become empty. */
export function removeIn(value: JsonValue, path: string[]): JsonValue {
  const [key, ...rest] = path
  if (key === undefined) return null
  if (!isTable(value) || !(key in value)) return value
  const { [key]: old, ...others } = value
  const next = rest.length ? removeIn(old!, rest) : null
  const isGone = !isTable(next) || Object.keys(next).length === 0
  if (rest.length && !isTable(old)) return value
  return (isGone ? others : { ...value, [key]: next }) as Table
}

export function valueIn(value: unknown, path: string[]): unknown {
  return path.reduce<unknown>((value, key) => Object(value)[key], value) ?? null
}

export function isSame(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}
