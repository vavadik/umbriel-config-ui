/** A shortcut as Umbriel reads it, such as `submap[resize],Mod+Shift+K`. */
export interface Chord {
  submap: string
  modifiers: string[]
  /** A modifier's name when it stands alone. */
  key: string
}

const MODIFIERS: Record<string, string> = {
  mod: 'Mod', ctrl: 'Ctrl', control: 'Ctrl', alt: 'Alt', shift: 'Shift', super: 'Super', logo: 'Super', win: 'Super',
}
const ORDER = ['Mod', 'Ctrl', 'Alt', 'Shift', 'Super']
export const WHEELS = ['WheelUp', 'WheelDown', 'WheelLeft', 'WheelRight']
export const BUTTONS = ['MouseLeft', 'MouseRight', 'MouseMiddle', 'MouseBack', 'MouseForward']

const find = (names: string[], name: string) => names.find((other) => other.toLowerCase() === name.toLowerCase())

/** Null when Umbriel wouldn't accept it. It may still not know the key. */
export function parseChord(text: string): Chord | null {
  const [, submap = '', keys] = /^(?:submap\[([^\]]+)\],?)?(.+)$/.exec(text) ?? []
  if (!keys || keys.startsWith('submap[')) return null
  const names = keys.split('+')
  if (names.some((name) => !name || /[\s,]/.test(name))) return null
  const last = names.pop()!
  const lone = MODIFIERS[last.toLowerCase()]
  if (lone) return names.length ? null : { submap, modifiers: [], key: lone }
  const modifiers = names.flatMap((name) => MODIFIERS[name.toLowerCase()] ?? [])
  const pointer = find([...WHEELS, ...BUTTONS], last)
  if (modifiers.length < names.length || (pointer && !names.length)) return null
  return { submap, modifiers: [...new Set(modifiers)], key: pointer ?? last }
}

/** With `Mod` replaced by the real key. */
function plain({ submap, modifiers, key }: Chord, modKey: string): string {
  const real = (name: string) => (name === 'Mod' ? modKey : name)
  return JSON.stringify([submap, [...new Set(modifiers.map(real))].sort(), real(key).toLowerCase()])
}

/** Equal for all spellings of the same keys. `modKey` is `general.mod_key`. */
export function chordKey(text: string, modKey: string): string {
  const chord = parseChord(text)
  return chord ? plain(chord, modKey) : text
}

/** Whether both mean the same keys. */
export function sameChord(a: string, b: string, modKey: string): boolean {
  return chordKey(a, modKey) === chordKey(b, modKey)
}

export function writeChord({ submap, modifiers, key }: Chord, modKey: string): string {
  const short = (name: string) => (name === modKey ? 'Mod' : name)
  const names = [...new Set(modifiers.map(short))].sort((a, b) => ORDER.indexOf(a) - ORDER.indexOf(b))
  return (submap && `submap[${submap}],`) + [...names, short(key)].join('+')
}

export const isWheel = ({ key }: Chord) => WHEELS.includes(key)
export const isLoneModifier = ({ key }: Chord) => ORDER.includes(key)
