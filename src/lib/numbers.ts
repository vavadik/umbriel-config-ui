import type { SchemaOption } from '@/bindings/SchemaOption'

type Problem = { key: 'number' | 'whole' | 'range' | 'min' | 'max'; params: Record<string, number> }

/** Accepts a comma for the decimals. NaN when it isn't a number. */
export function readNumber(text: string): number {
  return text.trim() === '' ? NaN : Number(text.replace(',', '.'))
}

/** What is wrong with a typed number, as a key of `setting.invalid`. */
export function numberProblem(number: number, option: SchemaOption): Problem | null {
  const { min, max } = option
  const isWhole = option.type.startsWith('int')
  if (!Number.isFinite(number)) return { key: isWhole ? 'whole' : 'number', params: {} }
  if (isWhole && !Number.isInteger(number)) return { key: 'whole', params: {} }
  if ((min === null || number >= min) && (max === null || number <= max)) return null
  if (min !== null && max !== null) return { key: 'range', params: { min, max } }
  return min !== null ? { key: 'min', params: { min } } : { key: 'max', params: { max: max! } }
}
