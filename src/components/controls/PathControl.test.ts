import { makeSetting, openControl } from '@/test/control'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const shader = makeSetting({ type: 'string', format: 'path' })

test('a chosen file is saved, and cancelling changes nothing', async () => {
  let answer: string | null = null
  const calls: unknown[] = []
  mockIPC((command, payload) => {
    calls.push([command, payload])
    return answer
  })
  const control = openControl(shader, '/a.frag')
  await control.button('Choose…').trigger('click')
  await flushPromises()
  expect(calls).toEqual([['choose_file', { title: 'Thing', current: '/a.frag' }]])
  expect(control.saved).toEqual([])
  answer = '/b.frag'
  await control.button('Choose…').trigger('click')
  await flushPromises()
  expect(control.saved).toEqual(['/b.frag'])
})

test('a path can be typed', async () => {
  const control = openControl(shader)
  await control.field('Thing').setValue('~/c.frag')
  await control.field('Thing').trigger('blur')
  expect(control.saved).toEqual(['~/c.frag'])
})
