/** Where a display is on the desktop, in the units that windows use. */
export interface Box {
  id: string
  x: number
  y: number
  width: number
  height: number
}

/** The size on the desktop. `mode` starts with a resolution such as `2560x1440`. */
export function logicalSize(mode: string, scale: number, transform: string): { width: number; height: number } {
  const [, width = 0, height = 0] = (/^(\d+)x(\d+)/.exec(mode) ?? []).map(Number)
  const isTurned = /(90|270)$/.test(transform)
  // Umbriel rounds down and works with 32 bits: 1920 at 1.2 is 1599. Anything else would leave
  // gaps between displays.
  const scaled = (side: number) => Math.floor(Math.fround(side / Math.fround(scale)))
  return isTurned ? { width: scaled(height), height: scaled(width) } : { width: scaled(width), height: scaled(height) }
}

const right = (box: Box) => box.x + box.width
const bottom = (box: Box) => box.y + box.height
/** How far two boxes share a range. 0 when they only touch, less when there is a gap. */
const sharedX = (a: Box, b: Box) => Math.min(right(a), right(b)) - Math.max(a.x, b.x)
const sharedY = (a: Box, b: Box) => Math.min(bottom(a), bottom(b)) - Math.max(a.y, b.y)
const overlaps = (a: Box, b: Box) => sharedX(a, b) > 0 && sharedY(a, b) > 0
/** The pointer can't pass through a corner. */
const isPassable = (a: Box, b: Box) => {
  const [x, y] = [sharedX(a, b), sharedY(a, b)]
  return x >= 0 && y >= 0 && (x > 0 || y > 0)
}

/** Where a dragged display goes when edges or middles are within `reach`. */
export function snap(box: Box, others: Box[], reach: number): { x: number; y: number } {
  const nearest = (value: number, targets: number[]) => {
    const near = targets.filter((target) => Math.abs(target - value) <= reach)
    return near.sort((a, b) => Math.abs(a - value) - Math.abs(b - value))[0] ?? value
  }
  const lines = (start: number, size: number, own: number) =>
    [start - own, start, start + (size - own) / 2, start + size - own, start + size].map(Math.round)
  return {
    x: nearest(box.x, others.flatMap((other) => lines(other.x, other.width, box.width))),
    y: nearest(box.y, others.flatMap((other) => lines(other.y, other.height, box.height))),
  }
}

export type Problem = { kind: 'gap'; id: string } | { kind: 'overlap'; id: string; other: string }

/** Displays the pointer can't reach from the first one, and displays that cover each other. */
export function problems(boxes: Box[]): Problem[] {
  const reached = new Set(boxes.slice(0, 1))
  // A set also visits what is added on the way.
  for (const from of reached) boxes.filter((box) => isPassable(from, box)).forEach((box) => reached.add(box))
  return boxes.flatMap((box, index): Problem[] => {
    const covered = boxes.slice(0, index).filter((other) => overlaps(box, other))
    if (!reached.has(box)) return [{ kind: 'gap', id: box.id }]
    return covered.map((other) => ({ kind: 'overlap', id: box.id, other: other.id }))
  })
}

/** Gives a display another size. Everything to its right and below moves along. */
export function resized(boxes: Box[], id: string, size: { width: number; height: number }): Box[] {
  const old = boxes.find((box) => box.id === id)
  if (!old) return boxes
  const gaps = (all: Box[]) => new Set(problems(all).filter(({ kind }) => kind === 'gap').map((problem) => problem.id))
  const before = gaps(boxes)
  let next = boxes.map((box) => {
    if (box === old) return { ...box, ...size }
    if (box.x >= right(old)) return { ...box, x: box.x + size.width - old.width }
    if (box.y >= bottom(old)) return { ...box, y: box.y + size.height - old.height }
    return box
  })
  for (const lost of gaps(next)) {
    if (before.has(lost)) continue
    next = next.map((box) => (box.id === lost ? attach(box, next.filter((other) => other.id !== lost)) : box))
  }
  return next
}

/** Moves a display to the nearest place where it touches another one and covers none. */
export function attach(box: Box, others: Box[]): Box {
  const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high)
  const places = others.flatMap((other) => {
    // Along the edge it stays where it is, as long as enough of it touches.
    const share = (own: number, size: number) => Math.min(own, size) / 2
    const x = Math.round(clamp(box.x, other.x - box.width + share(box.width, other.width), right(other) - share(box.width, other.width)))
    const y = Math.round(clamp(box.y, other.y - box.height + share(box.height, other.height), bottom(other) - share(box.height, other.height)))
    const besides = [other.x - box.width, right(other)].flatMap((x) => [y, other.y].map((y) => ({ x, y })))
    const above = [other.y - box.height, bottom(other)].flatMap((y) => [x, other.x].map((x) => ({ x, y })))
    return [...besides, ...above]
  })
  const distance = ({ x, y }: { x: number; y: number }) => Math.hypot(x - box.x, y - box.y)
  const free = places.map((place) => ({ ...box, ...place })).filter((place) => !others.some((other) => overlaps(place, other)))
  // To the right of everything there is always room.
  return free.sort((a, b) => distance(a) - distance(b))[0] ?? box
}

/**
 * Where Umbriel puts displays without a position: to the right of the rightmost one that has one,
 * in the order Umbriel lists them.
 */
export function automaticPositions(boxes: Box[], placed: Set<string>): Box[] {
  const fixed = boxes.filter((box) => placed.has(box.id))
  const last = fixed.reduce<Box | null>((last, box) => (!last || right(box) > right(last) ? box : last), null)
  let x = last ? right(last) : 0
  const y = last?.y ?? 0
  return boxes.map((box) => {
    if (placed.has(box.id)) return box
    const next = { ...box, x, y }
    x += box.width
    return next
  })
}
