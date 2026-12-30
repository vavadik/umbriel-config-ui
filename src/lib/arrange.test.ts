import { attach, automaticPositions, logicalSize, problems, resized, snap, type Box } from '@/lib/arrange'
import layout from '../../src-tauri/tests/fixtures/display-layout.json'

const box = (id: string, x: number, y: number, width = 1000, height = 500): Box => ({ id, x, y, width, height })
const at = (boxes: Box[]) => boxes.map(({ id, x, y }) => [id, x, y])

describe('logicalSize', () => {
  test.each([
    ['3840x2160@144', 1.5, 'normal', 2560, 1440],
    ['3840x2160@144', 1.5, '90', 1440, 2560],
    ['3840x2160@144', 1.5, 'flipped-270', 1440, 2560],
    ['3840x2160', 1.5, 'flipped-180', 2560, 1440],
    // Umbriel rounds down.
    ['1280x720', 1.1, 'normal', 1163, 654],
    ['1280x720', 1.75, 'normal', 731, 411],
    ['1280x720', 0.75, 'normal', 1706, 960],
  ])('%s at %d, turned %s', (mode, scale, transform, width, height) => {
    expect(logicalSize(mode, scale, transform)).toEqual({ width, height })
  })
})

describe('snap', () => {
  const others = [box('b', 1000, 0, 800, 600)]
  test.each([
    ['its right edge to the left one', 12, 300, 0, 300],
    ['its left edge to the right one', 1790, 300, 1800, 300],
    ['both tops', 1810, -15, 1800, 0],
    ['both bottoms', 1800, 90, 1800, 100],
    ['the middles', 1800, 55, 1800, 50],
    ['nothing', 1900, 300, 1900, 300],
  ])('%s', (_, x, y, toX, toY) => {
    expect(snap(box('a', x, y), others, 20)).toEqual({ x: toX, y: toY })
  })
  test('the nearest wins', () => {
    expect(snap(box('a', 1809, 300), [...others, box('c', 1812, 5000)], 20).x).toBe(1812)
  })
})

describe('problems', () => {
  test('none for one display, or for neighbors', () => {
    expect(problems([box('a', 0, 0)])).toEqual([])
    expect(problems([box('a', 0, 0), box('b', 1000, 100), box('c', 0, 500)])).toEqual([])
  })
  test('a gap, also when only the corners touch', () => {
    expect(problems([box('a', 0, 0), box('b', 1001, 0)])).toEqual([{ kind: 'gap', id: 'b' }])
    expect(problems([box('a', 0, 0), box('b', 1000, 500)])).toEqual([{ kind: 'gap', id: 'b' }])
  })
  test('a pair that is far from the others', () => {
    const boxes = [box('a', 0, 0), box('b', 1000, 0), box('c', 9000, 0), box('d', 10000, 0)]
    expect(problems(boxes)).toEqual([{ kind: 'gap', id: 'c' }, { kind: 'gap', id: 'd' }])
  })
  test('an overlap is named once and lets the pointer through', () => {
    expect(problems([box('a', 0, 0), box('b', 999, 0)])).toEqual([{ kind: 'overlap', id: 'b', other: 'a' }])
  })
})

describe('resized', () => {
  test('neighbors to the right and below move along, and come back', () => {
    const start = [box('a', 0, 0, 1920, 1080), box('b', 1920, 200), box('c', 2920, 0), box('d', 0, 1080), box('e', -1000, 0)]
    let boxes = start
    for (const scale of [1.25, 1.75, 1]) {
      boxes = resized(boxes, 'a', logicalSize('1920x1080', scale, 'normal'))
      expect(problems(boxes)).toEqual([])
    }
    expect(boxes).toEqual(start)
  })
  test('a neighbor that would lose touch is attached again', () => {
    const boxes = resized([box('a', 0, 0, 1000, 1000), box('b', 1000, 900)], 'a', { width: 500, height: 500 })
    expect(problems(boxes)).toEqual([])
  })
  test('a gap that was there before stays', () => {
    const boxes = resized([box('a', 0, 0), box('b', 5000, 0)], 'a', { width: 500, height: 500 })
    expect(at(boxes)).toEqual([['a', 0, 0], ['b', 4500, 0]])
  })
})

describe('attach', () => {
  test('goes to the nearest free edge', () => {
    expect(attach(box('b', 1300, 20), [box('a', 0, 0)])).toEqual(box('b', 1000, 20))
    expect(attach(box('b', 100, 700), [box('a', 0, 0)])).toEqual(box('b', 100, 500))
  })
  test('never covers a third display', () => {
    const others = [box('a', 0, 0), box('b', 1000, 0)]
    const placed = attach(box('c', 900, 100), others)
    expect(problems([...others, placed])).toEqual([])
  })
  test('alone it stays where it is', () => {
    expect(attach(box('a', 7, 8), [])).toEqual(box('a', 7, 8))
  })
})

describe('automaticPositions', () => {
  test('from left to right in the given order', () => {
    const boxes = [box('b', 9, 9), box('a', 50, 50, 700), box('c', 0, 0)]
    expect(at(automaticPositions(boxes, new Set()))).toEqual([['b', 0, 0], ['a', 1000, 0], ['c', 1700, 0]])
  })
  test('to the right of the rightmost one that has a place', () => {
    const boxes = [box('a', 0, 0), box('b', 5000, 300, 640), box('c', 100, 0)]
    expect(at(automaticPositions(boxes, new Set(['b', 'c'])))).toEqual([['a', 5640, 300], ['b', 5000, 300], ['c', 100, 0]])
  })
})

// `pnpm test:umbriel` checks that Umbriel does the same.
describe('like Umbriel', () => {
  test.each(layout.sizes)('$mode at $scale, turned $transform', ({ mode, scale, transform, width, height }) => {
    expect(logicalSize(mode, scale, transform)).toEqual({ width, height })
  })
  test.each(layout.automatic)('automatic places among $placed', ({ placed, result }) => {
    const boxes = layout.displays.map(({ name, mode }, index) => {
      const [x, y] = placed[index] ?? [0, 0]
      return { id: name, x: x!, y: y!, ...logicalSize(mode, 1, 'normal') }
    })
    const fixed = new Set(layout.displays.filter((_, index) => placed[index]).map(({ name }) => name))
    expect(automaticPositions(boxes, fixed).map(({ x, y }) => [x, y])).toEqual(result)
  })
})
