import { makeSetting, openControl } from '@/test/control'
import { enableAutoUnmount } from '@vue/test-utils'

enableAutoUnmount(afterEach)

const values = ['minimize', 'maximize', 'close']

test('keeps the order of the file and adds at the end', async () => {
  const control = openControl(makeSetting({ type: 'string_array', values }), ['close', 'minimize'])
  await control.field('maximize').setValue(true)
  await control.field('close').setValue(false)
  expect(control.saved).toEqual([
    ['close', 'minimize', 'maximize'],
    ['minimize', 'maximize'],
  ])
})

test('unknown values stay and are shown', async () => {
  const control = openControl(makeSetting({ type: 'string_array', values }), ['shade', 'close'])
  expect(control.field('shade').element.checked).toBe(true)
  await control.field('close').setValue(false)
  expect(control.saved).toEqual([['shade']])
})

test('a single word becomes a list', async () => {
  const control = openControl(makeSetting({ type: 'enum_or_array', values: ['tiled', 'floating'] }), 'tiled')
  expect(control.field('tiled').element.checked).toBe(true)
  await control.field('floating').setValue(true)
  await control.field('tiled').setValue(false)
  expect(control.saved).toEqual([['tiled', 'floating'], ['floating']])
})
