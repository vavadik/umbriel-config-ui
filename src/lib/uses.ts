import { allCards, type Card, type Section, type Setting } from './sections'

export interface Use {
  section: Section
  card: Card
  setting: Setting
}

/** The settings that name this curve or effect, also inside lists. */
export function usesOf(kind: 'curve' | 'effect', name: string, sections: Section[]): Use[] {
  const isUse = ({ option, value }: Setting) => {
    if (option.format === kind) return Array.isArray(value) ? value.includes(name) : value === name
    return kind === 'effect' && option.format === 'action' && actionsIn(value).some((action) => usesEffect(action, name))
  }
  return sections.flatMap((section) =>
    allCards(section).flatMap((card) => card.settings.filter(isUse).map((setting) => ({ section, card, setting }))),
  )
}

/** A keybind is an action, or a table with actions. */
function actionsIn(value: unknown): string[] {
  const { action, release } = Object(value) as Record<string, unknown>
  return [value, action, release].filter((action) => typeof action === 'string')
}

/** Such as `effect-border-set glow --window 1` */
function usesEffect(action: string, name: string): boolean {
  const [command, ...words] = action.split(/\s+/)
  return command!.startsWith('effect-') && words.includes(name)
}
