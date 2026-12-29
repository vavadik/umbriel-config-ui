import { makeSetting, openControl } from '@/test/control'
import { enableAutoUnmount } from '@vue/test-utils'

enableAutoUnmount(afterEach)

const position = makeSetting({ path: 'output.<name>.position', type: 'int_array', min: -100000, max: 100000 })
const leaveTo = (relatedTarget: Element | null) => ({ relatedTarget })

test('saves both numbers together, after leaving both', async () => {
  const control = openControl(position, [0, 0])
  const [x, y] = [control.field('Thing: X'), control.field('Thing: Y')]
  await x.setValue('100')
  await x.trigger('focusout', leaveTo(y.element))
  expect(control.saved).toEqual([])
  await y.trigger('focusout', leaveTo(null))
  expect(control.saved).toEqual([[100, 0]])
  await y.trigger('focusout', leaveTo(null))
  expect(control.saved).toHaveLength(1)
})

test('needs both numbers, and whole ones', async () => {
  const control = openControl(position)
  const x = control.field('Thing: X')
  await x.setValue('5')
  await x.trigger('keydown', { key: 'Enter' })
  expect(control.wrapper.get('[role=alert]').text()).toBe('Enter a whole number.')
  await control.field('Thing: Y').setValue('-1.5')
  await x.trigger('keydown', { key: 'Enter' })
  expect(control.saved).toEqual([])
  await control.field('Thing: Y').setValue('-15')
  await x.trigger('keydown', { key: 'Enter' })
  expect(control.saved).toEqual([[5, -15]])
})
