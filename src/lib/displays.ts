import type { Display } from '@/bindings/Display'

export interface UsedSection {
  name: string
  /** False when the first change makes it. */
  exists: boolean
  /** A section for the same display that Umbriel doesn't look at. */
  ignored: string | null
}

const isSameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase()

/** Two monitors that report the same name can only be told apart by their ports. */
export function canFollow(display: Display, all: Display[]): boolean {
  const name = display.config_name
  return !!name && all.filter((other) => other.config_name && isSameName(other.config_name, name)).length === 1
}

/** The config section Umbriel uses for a display. The one for the monitor wins over the one for the port. */
export function sectionOf(
  display: Display,
  all: Display[],
  sections: string[],
  choice: 'monitor' | 'port' = 'monitor',
): UsedSection {
  const find = (name: string | null) => sections.find((section) => name && isSameName(section, name)) ?? null
  const [byMonitor, byPort] = [find(display.config_name), find(display.name)]
  const name = byMonitor ?? byPort
  if (name) return { name, exists: true, ignored: byMonitor && byPort }
  const follows = choice === 'monitor' && canFollow(display, all)
  return { name: follows ? display.config_name! : display.name, exists: false, ignored: null }
}

export function notConnected(sections: string[], all: Display[]): string[] {
  const names = all.flatMap(({ name, config_name }) => [name, config_name ?? name])
  return sections.filter((section) => !names.some((name) => isSameName(name, section)))
}

export const HIGHEST = ['highest_resolution', 'highest_refresh'] as const

export interface ModeChoice {
  resolution: string
  /** From high to low. Empty when the display names none. */
  rates: string[]
}

export function modeParts(mode: string): { resolution: string; rate: string | null } | null {
  const [, resolution, rate = null] = /^(\d+x\d+)(?:@(\d+(?:\.\d+)?))?$/.exec(mode) ?? []
  return resolution ? { resolution, rate } : null
}

function pixels(resolution: string): number {
  const [width, height] = resolution.split('x').map(Number)
  return width! * height!
}

export function modeChoices(modes: string[]): ModeChoice[] {
  const choices = new Map<string, Set<string>>()
  for (const mode of modes) {
    const parts = modeParts(mode)
    if (!parts) continue
    const rates = choices.get(parts.resolution) ?? new Set()
    if (parts.rate) rates.add(parts.rate)
    choices.set(parts.resolution, rates)
  }
  return [...choices]
    .map(([resolution, rates]) => ({ resolution, rates: [...rates].sort((a, b) => Number(b) - Number(a)) }))
    .sort((a, b) => pixels(b.resolution) - pixels(a.resolution))
}

/** The mode that a value of the config leads to. */
export function resolveMode(value: string | null, display: Display): string {
  if (value === null) return display.preferred_mode ?? display.mode ?? ''
  if (!HIGHEST.includes(value as never)) return value
  const all = display.modes.map((mode) => ({ mode, parts: modeParts(mode) })).filter(({ parts }) => parts)
  const size = (entry: (typeof all)[number]) => pixels(entry.parts!.resolution)
  const rate = (entry: (typeof all)[number]) => Number(entry.parts!.rate ?? 0)
  const [first, second] = value === 'highest_refresh' ? [rate, size] : [size, rate]
  return all.sort((a, b) => first(b) - first(a) || second(b) - second(a))[0]?.mode ?? display.mode ?? ''
}

/** Why a setting changes nothing right now, as a key of `displays.limit`. */
export function limitOf(key: string, display: Display, values: Record<string, unknown>): string | null {
  const isHdr = ['hdr', 'sdr_white', 'sdr_transfer'].includes(key)
  if (isHdr && display.can_hdr === false) return 'noHdr'
  if (isHdr && key !== 'hdr' && (values.hdr ?? 'off') === 'off') return 'onlyHdr'
  if (key === 'vrr' && !display.can_vrr) return 'noVrr'
  if (key === 'sdr_gamut' && (values.color_profile ?? 'none') === 'none') return 'needsProfile'
  if (key === 'min_workspaces' && (values.workspaces ?? 'dynamic') !== 'dynamic') return 'onlyDynamic'
  return null
}

/** The display's hardware can't do it, so changing it would make no sense. */
export const isImpossible = (limit: string | null) => limit === 'noHdr' || limit === 'noVrr'

export const GROUPS: { id: string; keys: string[] }[] = [
  { id: 'display', keys: ['enabled', 'mode', 'scale', 'transform', 'position', 'focus_at_startup'] },
  { id: 'color', keys: ['hdr', 'sdr_white', 'sdr_transfer', 'color_profile', 'sdr_gamut', 'bit_depth'] },
  { id: 'gaming', keys: ['vrr', 'tearing', 'direct_scanout'] },
  {
    id: 'workspaces',
    keys: ['workspaces', 'min_workspaces', 'cyclic_workspaces', 'workspace_axis', 'layout'],
  },
  { id: 'effects', keys: ['screen_effect', 'screen_cast_effect'] },
]

/** `key` is the path inside the section. A setting that is new in Umbriel belongs to `other`. */
export function groupOf(key: string): string {
  return GROUPS.find(({ keys }) => keys.includes(key.split('.')[0]!))?.id ?? 'other'
}
