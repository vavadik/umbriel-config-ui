import { makeSetting, openControl } from '@/test/control'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { Select } from '@/components/ui/select'

enableAutoUnmount(afterEach)
beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

const bezier = makeSetting({ path: 'animation.beziers.<name>', type: 'float_array', format: 'bezier' })

/** Drawn so that x goes from 0 to 1 in 100 pixels, and y from -0.25 to 1.25 in 150, upwards. */
function open(value: unknown = [0.2, 0, 0, 1], disabled = false) {
  const control = openControl(bezier, value, disabled)
  const handle = (name: 'First point' | 'Second point') => control.wrapper.get(`[role=slider][aria-label="${name}"]`)
  const plot = control.wrapper.find('[data-plot]')
  if (plot.exists()) plot.element.getBoundingClientRect = () => new DOMRect(0, 0, 100, 150)
  const at = (x: number, y: number) => ({ clientX: x * 100, clientY: (1.25 - y) * 100, pointerId: 1, button: 0 })
  const shown = () => control.wrapper.findAll('input').map((input) => input.element.value)
  return { ...control, handle, at, shown }
}

test('dragging a point saves once, on release', async () => {
  const { handle, at, saved, shown } = open()
  const first = handle('First point')
  await first.trigger('pointerdown', at(0.2, 0))
  await first.trigger('pointermove', at(0.4, 0.3))
  await first.trigger('pointermove', at(0.503, 0.756))
  expect(shown()).toEqual(['0.5', '0.76', '0', '1'])
  expect(saved).toEqual([])
  await first.trigger('pointerup', at(0.503, 0.756))
  expect(saved).toEqual([[0.5, 0.76, 0, 1]])
})

test('a point stays where Umbriel accepts it', async () => {
  const { handle, at, saved } = open()
  for (const [x, y] of [[-3, 9], [4, -7]] as const) {
    await handle('Second point').trigger('pointerdown', at(0, 1))
    await handle('Second point').trigger('pointermove', at(x, y))
    await handle('Second point').trigger('pointerup', at(x, y))
  }
  expect(saved).toEqual([[0.2, 0, 0, 2], [0.2, 0, 1, -1]])
})

test('a click, Escape and a lost pointer change nothing', async () => {
  const { handle, at, saved, shown } = open()
  const first = handle('First point')
  await first.trigger('pointerdown', at(0.2, 0))
  await first.trigger('pointerup', at(0.2, 0))
  for (const end of [
    () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })),
    () => first.trigger('pointercancel', at(0.9, 0.9)),
  ]) {
    await first.trigger('pointerdown', at(0.2, 0))
    await first.trigger('pointermove', at(0.9, 0.9))
    await end()
    await first.trigger('pointermove', at(0.8, 0.9))
    await first.trigger('pointerup', at(0.9, 0.9))
  }
  await vi.advanceTimersByTimeAsync(1000)
  expect(saved).toEqual([])
  expect(shown()).toEqual(['0.2', '0', '0', '1'])
})

test('points move with the arrow keys, and save after a pause or on leaving', async () => {
  const { handle, saved } = open()
  const first = handle('First point')
  expect(first.attributes('tabindex')).toBe('0')
  expect(first.attributes('aria-valuetext')).toBe('X 0.2, Y 0')
  await first.trigger('keydown', { key: 'ArrowRight' })
  await first.trigger('keydown', { key: 'ArrowUp', shiftKey: true })
  expect(first.attributes('aria-valuetext')).toBe('X 0.21, Y 0.1')
  expect(saved).toEqual([])
  await vi.advanceTimersByTimeAsync(500)
  expect(saved).toEqual([[0.21, 0.1, 0, 1]])
  await handle('Second point').trigger('keydown', { key: 'ArrowLeft' })
  await handle('Second point').trigger('keydown', { key: 'ArrowDown' })
  await handle('Second point').trigger('blur')
  expect(saved.at(-1)).toEqual([0.21, 0.1, 0, 0.99])
  await vi.advanceTimersByTimeAsync(500)
  expect(saved).toHaveLength(2)
})

test('numbers can be typed, and only Y may be outside', async () => {
  const { field, saved, wrapper } = open()
  await field('Second point: Y').setValue('-30.5')
  await field('Second point: Y').trigger('blur')
  expect(saved).toEqual([[0.2, 0, 0, -30.5]])
  await field('First point: X').setValue('1.2')
  await field('First point: X').trigger('blur')
  expect(saved).toHaveLength(1)
  expect(wrapper.get('[role=alert]').text()).not.toBe('')
})

test('the graph grows for points outside of it', async () => {
  const inside = (control: ReturnType<typeof open>) => {
    const [, , , height] = control.wrapper.get('[data-plot]').attributes('viewBox')!.split(' ').map(Number)
    return control.wrapper.findAll('[role=slider]').every((handle) => {
      const y = Number(handle.attributes('cy'))
      return y >= 0 && y <= height!
    })
  }
  expect(inside(open([0.2, -30, 0.5, 40]))).toBe(true)
  expect(inside(open([0, 0, 1, 1]))).toBe(true)
})

test.each([[[0.2, 0, 0]], [[1.2, 0, 0, 1]], [['a', 0, 0, 1]], ['ease']])('%j is shown as it is written', (value) => {
  const { wrapper, saved } = open(value)
  expect(wrapper.find('[data-plot]').exists()).toBe(false)
  expect(wrapper.html()).toBeTruthy()
  expect(saved).toEqual([])
})

test('a curve that can not be changed is only shown', async () => {
  const { wrapper, handle, at, saved } = open([0.2, 0, 0, 1], true)
  expect(handle('First point').attributes('tabindex')).toBeUndefined()
  await handle('First point').trigger('pointerdown', at(0.2, 0))
  await handle('First point').trigger('pointermove', at(0.5, 0.5))
  await handle('First point').trigger('pointerup', at(0.5, 0.5))
  await handle('First point').trigger('keydown', { key: 'ArrowUp' })
  await vi.advanceTimersByTimeAsync(500)
  expect(saved).toEqual([])
  expect(wrapper.findAll('input').every((input) => input.attributes('disabled') !== undefined)).toBe(true)
  expect(wrapper.findComponent(Select).exists()).toBe(false)
})

test('a ready-made curve is one change', async () => {
  const { wrapper, saved } = open()
  wrapper.findComponent(Select).vm.$emit('update:modelValue', 'overshoot')
  await flushPromises()
  expect(saved).toEqual([[0.34, 1.56, 0.64, 1]])
  expect(wrapper.findComponent(Select).text()).toContain('Overshoot')
})

describe('Play', () => {
  const animate = vi.fn()
  beforeEach(() => {
    animate.mockClear()
    Element.prototype.animate = animate
  })
  afterEach(() => vi.unstubAllGlobals())

  test('moves a dot with this curve, once asked to', async () => {
    const { button } = open()
    expect(animate).not.toHaveBeenCalled()
    await button('Play').trigger('click')
    expect(animate.mock.calls[0]![1]).toMatchObject({ easing: 'cubic-bezier(0.2, 0, 0, 1)' })
  })

  test('is not there for people who want less motion', () => {
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: query.includes('reduce'), media: query, addEventListener: () => {}, removeEventListener: () => {},
    }))
    expect(open().button('Play')).toBeUndefined()
  })
})
