/** One line of TOML. Empty when nothing is set. */
export function formatToml(value: unknown): string {
  if (value === null || value === undefined) return ''
  if (Array.isArray(value)) return `[${value.map(formatToml).join(', ')}]`
  if (typeof value === 'object') {
    const pairs = Object.entries(value).map(([key, item]) => `${formatKey(key)} = ${formatToml(item)}`)
    return pairs.length ? `{ ${pairs.join(', ')} }` : '{}'
  }
  if (typeof value === 'number') return String(withoutNoise(value))
  return JSON.stringify(value)
}

/** Umbriel stores fractions in 32 bits, so 0.9 arrives as 0.8999999761581421. */
export function withoutNoise(number: number): number {
  return Number.isInteger(number) ? number : Number(number.toPrecision(6))
}

function formatKey(key: string): string {
  return /^[\w-]+$/.test(key) ? key : JSON.stringify(key)
}
