import { hasConditions } from './matching'
import type { Setting } from './sections'

export interface Part {
  label: string
  /** Null for something that is simply on. */
  value: unknown
  isOff: boolean
}

/** More than this doesn't fit on a line. */
const MOST = 3

/** A rule as "when this, then that". `when` is empty for a rule that applies to everything. */
export function summary(value: unknown, settings: Setting[]): { when: Part[]; then: Part[]; more: number } {
  const set = settings.filter((setting) => setting.value !== null)
  const isCondition = (setting: Setting) => setting.field[0] === 'match'
  const when = hasConditions(value) ? set.filter(isCondition) : []
  const then = set.filter((setting) => !isCondition(setting))
  return { when: when.map(partOf), then: then.slice(0, MOST).map(partOf), more: Math.max(0, then.length - MOST) }
}

function partOf({ description, value }: Setting): Part {
  return { label: description.label, value: typeof value === 'boolean' ? null : value, isOff: value === false }
}
