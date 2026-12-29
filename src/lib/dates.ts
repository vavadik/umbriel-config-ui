/** Shows a time such as `2026-12-29T18-00-00Z` in the user's language and time zone. */
export function formatTime(text: string): string {
  const date = new Date(text.replace(/T(\d\d)-(\d\d)-(\d\d)Z$/, 'T$1:$2:$3Z'))
  if (Number.isNaN(date.getTime())) return text
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(date)
}

/** Today as `2026-12-29`, for file names. */
export function today(): string {
  const now = new Date()
  const two = (number: number) => String(number).padStart(2, '0')
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`
}
