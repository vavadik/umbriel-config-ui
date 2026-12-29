import { makeSetting, openControl } from '@/test/control'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

enableAutoUnmount(afterEach)

const strings = makeSetting({ type: 'string_array', default: [] })
const values = (control: ReturnType<typeof openControl>) =>
  control.wrapper.findAll('input').map((input) => input.element.value)

test('Enter adds an entry and starts the next one', async () => {
  const control = openControl(strings, ['a'])
  await control.button('Add').trigger('click')
  const field = control.field('Thing: new entry')
  expect(document.activeElement).toBe(field.element)
  await field.setValue('b')
  await field.trigger('keydown', { key: 'Enter' })
  await flushPromises()
  expect(control.saved).toEqual([['a', 'b']])
  expect(values(control)).toEqual(['a', 'b', ''])
  expect(document.activeElement).toBe(control.field('Thing: new entry').element)
})

test('an empty entry is dropped', async () => {
  const control = openControl(strings, ['a', 'b'])
  await control.button('Add').trigger('click')
  await control.field('Thing: new entry').trigger('blur')
  expect(values(control)).toEqual(['a', 'b'])
  expect(control.saved).toEqual([])
  await control.field('Thing: entry 1').setValue(' ')
  await control.field('Thing: entry 1').trigger('blur')
  expect(control.saved).toEqual([['b']])
})

test('typing changes one entry, and Escape restores it', async () => {
  const control = openControl(strings, ['a', 'b'])
  const field = control.field('Thing: entry 2')
  await field.setValue('x')
  await field.trigger('keydown', { key: 'Escape' })
  expect(field.element.value).toBe('b')
  await field.setValue('c d')
  await field.trigger('blur')
  expect(control.saved).toEqual([['a', 'c d']])
})

test('entries move with buttons', async () => {
  const control = openControl(strings, ['a', 'b', 'c'])
  expect(control.button('Move entry 1 up').attributes('disabled')).toBeDefined()
  expect(control.button('Move entry 3 down').attributes('disabled')).toBeDefined()
  await control.button('Move entry 1 down').trigger('click')
  await control.button('Move entry 3 up').trigger('click')
  expect(control.saved).toEqual([
    ['b', 'a', 'c'],
    ['b', 'c', 'a'],
  ])
})

test('entries move by dragging', async () => {
  const control = openControl(strings, ['a', 'b', 'c'])
  control.wrapper.findAll('li').forEach((row, index) => {
    row.element.getBoundingClientRect = () => new DOMRect(0, index * 30, 200, 30)
  })
  const handle = control.button('Drag entry 1')
  const at = (clientY: number) => ({ clientY, pointerId: 1, button: 0 })
  await handle.trigger('pointerdown', at(15))
  await handle.trigger('pointermove', at(80))
  expect(control.saved).toEqual([])
  await handle.trigger('pointerup', at(80))
  expect(control.saved).toEqual([['b', 'c', 'a']])
  // Escape and a lost pointer leave everything where it was.
  for (const end of [
    () => handle.trigger('pointercancel', at(80)),
    () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })),
  ]) {
    await handle.trigger('pointerdown', at(15))
    await handle.trigger('pointermove', at(80))
    await end()
    await handle.trigger('pointerup', at(80))
  }
  expect(control.saved).toHaveLength(1)
})

test('removing one saves at once and keeps the focus close', async () => {
  const control = openControl(strings, ['a', 'b'])
  await control.button('Remove entry 1').trigger('click')
  await flushPromises()
  expect(control.saved).toEqual([['b']])
  expect(document.activeElement).toBe(control.field('Thing: entry 1').element)
  await control.button('Remove entry 1').trigger('click')
  await flushPromises()
  expect(control.saved).toEqual([['b'], []])
  expect(document.activeElement).toBe(control.button('Add').element)
})

test('numbers are checked', async () => {
  const control = openControl(makeSetting({ type: 'float_array', min: 0.1, max: 4 }), [0.33333334, 1])
  expect(values(control)).toEqual(['0.333333', '1'])
  const field = control.field('Thing: entry 2')
  for (const [text, message] of [
    ['1x', 'Enter a number.'],
    ['9', 'between 0.1 and 4'],
  ]) {
    await field.setValue(text)
    await field.trigger('blur')
    expect(control.wrapper.get('[role=alert]').text()).toContain(message)
  }
  expect(control.saved).toEqual([])
  await field.setValue('0,5')
  await field.trigger('blur')
  expect(control.saved).toEqual([[0.33333334, 0.5]])
  expect(control.wrapper.find('[role=alert]').exists()).toBe(false)
})

test('one pattern is plain text, two are a list', async () => {
  const control = openControl(makeSetting({ type: 'string_or_string_array' }), 'a')
  await control.button('Add').trigger('click')
  await control.field('Thing: new entry').setValue('b')
  await control.field('Thing: new entry').trigger('blur')
  await control.button('Remove entry 1').trigger('click')
  await control.button('Remove entry 1').trigger('click')
  expect(control.saved).toEqual([['a', 'b'], 'b', null])
})

test('a list that is only shown has no buttons', () => {
  const { wrapper } = openControl(strings, ['a'], true)
  expect(wrapper.findAll('button')).toEqual([])
  expect(wrapper.get('input').attributes('disabled')).toBeDefined()
})

test('leaving a field without typing changes nothing, and spaces in texts stay', async () => {
  const control = openControl(strings, [' - Videos$', ''])
  await control.field('Thing: entry 1').trigger('blur')
  await control.field('Thing: entry 2').trigger('blur')
  await control.field('Thing: entry 2').trigger('keydown', { key: 'Enter' })
  expect(control.saved).toEqual([])
  await control.field('Thing: entry 1').setValue(' - Music')
  await control.field('Thing: entry 1').trigger('blur')
  expect(control.saved).toEqual([[' - Music', '']])
})
