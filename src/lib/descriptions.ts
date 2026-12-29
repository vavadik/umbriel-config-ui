import { parse } from 'smol-toml'
import { sharedLayoutPath, splitSchemaPath } from './schema-path'

export interface Description {
  label: string
  description: string | null
  unit: string | null
  restart: boolean
}

type Entries = Record<string, Partial<Description>>

const files = import.meta.glob<string>('../../descriptions/*.toml', {
  query: '?raw',
  eager: true,
  import: 'default',
})

const languages: Record<string, Entries> = Object.fromEntries(
  Object.entries(files).map(([path, text]) => [path.replace(/^.*\/(.+)\.toml$/, '$1'), parse(text) as Entries]),
)

export function describe(schemaPath: string, locale: string): Description {
  const paths = [schemaPath, sharedLayoutPath(schemaPath)]
  const candidates = [locale, 'en'].flatMap((language) => paths.map((path) => path && languages[language]?.[path]))
  const found = candidates.find((entry) => !!entry) || {}
  return {
    label: found.label ?? humanize(splitSchemaPath(schemaPath).at(-1)!),
    description: found.description ?? null,
    unit: found.unit ?? null,
    restart: found.restart ?? false,
  }
}

export function humanize(key: string): string {
  const words = key.replace('[]', '').replaceAll('_', ' ').trim()
  return words.charAt(0).toUpperCase() + words.slice(1)
}
