import { createAppI18n, pickLocale } from '@/i18n'

test('picks an exact, then base language, then English', () => {
  expect(pickLocale('pt-BR', ['en', 'pt-BR', 'pt'])).toBe('pt-BR')
  expect(pickLocale('de-AT', ['en', 'de'])).toBe('de')
  expect(pickLocale('fr-FR', ['en'])).toBe('en')
})

test('missing texts fall back to English', () => {
  const i18n = createAppI18n('xx', { xx: { app: { search: 'XX' } } })
  expect(i18n.global.t('app.search')).toBe('XX')
  expect(i18n.global.t('app.title')).toBe('Umbriel Settings')
})
