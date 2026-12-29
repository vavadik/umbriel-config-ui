import { allCards, type Card, type Section, type Setting } from './sections'

export interface SearchResult {
  section: Section
  settings: Setting[]
}

/** Settings that contain every word of the query in their name, help or TOML path. */
export function searchSettings(sections: Section[], query: string): SearchResult[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length === 0) return []

  const matches = (card: Card, { description, path, schemaPath }: Setting) => {
    const text = [card.title, description.label, description.description, path.join('.'), schemaPath]
    const lowerCase = text.join('\n').toLowerCase()
    return words.every((word) => lowerCase.includes(word))
  }
  return sections
    .map((section) => ({
      section,
      settings: allCards(section).flatMap((card) => card.settings.filter((setting) => matches(card, setting))),
    }))
    .filter((result) => result.settings.length > 0)
}
