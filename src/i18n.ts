import { createI18n } from 'vue-i18n'
import type en from './locales/en.json'

declare module 'vue-i18n' {
  // The English file defines which texts exist.
  // eslint-disable-next-line @typescript-eslint/no-empty-object-type
  export interface DefineLocaleMessage extends MessageSchema {}
}

type MessageSchema = typeof en

const files = import.meta.glob<Record<string, object>>('./locales/*.json', {
  eager: true,
  import: 'default',
})

const messages = Object.fromEntries(
  Object.entries(files).map(([path, texts]) => [path.replace(/^.*\/(.+)\.json$/, '$1'), texts]),
)

export function pickLocale(system: string, available: string[]): string {
  const base = system.split('-')[0]!
  return [system, base].find((locale) => available.includes(locale)) ?? 'en'
}

/** `extra` adds languages that aren't in `locales/`, which tests use. */
export function createAppI18n(locale?: string, extra: Record<string, object> = {}) {
  const all = { ...messages, ...extra }
  return createI18n({
    legacy: false,
    locale: locale ?? pickLocale(navigator.language, Object.keys(all)),
    fallbackLocale: 'en',
    missingWarn: false,
    fallbackWarn: false,
    messages: all as Record<string, MessageSchema>,
  })
}
