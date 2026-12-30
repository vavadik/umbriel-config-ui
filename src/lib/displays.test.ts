import { GROUPS, groupOf, limitOf, modeChoices, modeParts, notConnected, resolveMode, sectionOf } from '@/lib/displays'
import { makeDisplay } from '@/test/displays'
import { schema } from '@/test/state'

const display = makeDisplay({ name: 'DP-1', config_name: 'Acme Vista A1' })

describe('sectionOf', () => {
  const of = (sections: string[], choice?: 'monitor' | 'port', all = [display]) => sectionOf(display, all, sections, choice)
  test('the identity section wins', () => {
    expect(of(['DP-1', 'Acme Vista A1'])).toEqual({ name: 'Acme Vista A1', exists: true, ignored: 'DP-1' })
  })
  test('names ignore case', () => {
    expect(of(['dp-1'])).toEqual({ name: 'dp-1', exists: true, ignored: null })
  })
  test('a new display follows the monitor unless the port is chosen', () => {
    expect(of([])).toEqual({ name: 'Acme Vista A1', exists: false, ignored: null })
    expect(of([], 'port').name).toBe('DP-1')
  })
  test('a choice changes nothing once there are settings', () => {
    expect(of(['DP-1'], 'monitor').name).toBe('DP-1')
  })
  test('twins and displays without a name use their ports', () => {
    const twin = makeDisplay({ name: 'DP-2', config_name: 'acme vista a1' })
    expect(of([], 'monitor', [display, twin]).name).toBe('DP-1')
    const unknown = makeDisplay({ name: 'eDP-1' })
    expect(sectionOf(unknown, [unknown], [], 'monitor').name).toBe('eDP-1')
  })
  test('sections of displays that are not connected', () => {
    expect(notConnected(['dp-1', 'ACME vista A1', 'Old TV'], [display])).toEqual(['Old TV'])
  })
})

test('modes are grouped by resolution, the largest and fastest first', () => {
  const modes = ['1920x1080@60', '2560x1440@59.951', '2560x1440@143.912', '1920x1080@60', '800x600']
  expect(modeChoices(modes)).toEqual([
    { resolution: '2560x1440', rates: ['143.912', '59.951'] },
    { resolution: '1920x1080', rates: ['60'] },
    { resolution: '800x600', rates: [] },
  ])
})

test('modes are taken apart', () => {
  expect(modeParts('2560x1440@143.912')).toEqual({ resolution: '2560x1440', rate: '143.912' })
  expect(modeParts('2560x1440')).toEqual({ resolution: '2560x1440', rate: null })
  expect(modeParts('highest_refresh')).toBeNull()
})

test('keywords stand for one of the modes', () => {
  const screen = makeDisplay({ modes: ['3840x2160@60', '3840x2160@120', '1920x1080@240', '1280x720@240'], mode: '3840x2160@60' })
  expect(resolveMode('highest_refresh', screen)).toBe('1920x1080@240')
  expect(resolveMode('highest_resolution', screen)).toBe('3840x2160@120')
  expect(resolveMode('1000x1000', screen)).toBe('1000x1000')
  expect(resolveMode(null, screen)).toBe('3840x2160@60')
})

test('limits', () => {
  const able = makeDisplay()
  const unable = makeDisplay({ can_hdr: false, can_vrr: false })
  expect(limitOf('hdr', unable, {})).toBe('noHdr')
  expect(limitOf('hdr', makeDisplay({ can_hdr: null }), {})).toBeNull()
  expect(limitOf('hdr', able, {})).toBeNull()
  expect(limitOf('vrr', unable, {})).toBe('noVrr')
  expect(limitOf('sdr_white', able, {})).toBe('onlyHdr')
  expect(limitOf('sdr_transfer', able, { hdr: 'auto' })).toBeNull()
  expect(limitOf('sdr_white', unable, {})).toBe('noHdr')
  expect(limitOf('sdr_gamut', able, { color_profile: 'none' })).toBe('needsProfile')
  expect(limitOf('sdr_gamut', able, { color_profile: 'edid' })).toBeNull()
  expect(limitOf('min_workspaces', able, {})).toBeNull()
  expect(limitOf('min_workspaces', able, { workspaces: 4 })).toBe('onlyDynamic')
  expect(limitOf('tearing', unable, {})).toBeNull()
})

test('every display setting has a group', () => {
  const keys = schema.options.filter(({ path, type }) => path.startsWith('output.<name>.') && type !== 'table')
  expect(keys.length).toBeGreaterThan(20)
  for (const { path } of keys) expect([path, groupOf(path.split('.').slice(2).join('.'))]).not.toContain('other')
  expect(groupOf('new_thing')).toBe('other')
  expect(GROUPS.map(({ id }) => id)).toEqual(['display', 'color', 'gaming', 'workspaces', 'effects'])
})
