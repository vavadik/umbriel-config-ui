import type { Display } from '@/bindings/Display'

export function makeDisplay(change: Partial<Display> = {}): Display {
  const mode = change.mode ?? '1920x1080@60'
  return {
    name: 'DP-1',
    config_name: null,
    description: '',
    label: 'DP-1',
    modes: ['1920x1080@60'],
    mode,
    preferred_mode: mode,
    enabled: true,
    position: [0, 0],
    scale: 1,
    transform: 'normal',
    hdr_active: false,
    can_hdr: true,
    can_vrr: true,
    ...change,
  }
}

/** Two that are on, side by side, and one that is off. */
export const threeDisplays = (): Display[] => [
  makeDisplay({
    config_name: 'Acme Vista 27 A1',
    description: 'Acme Vista 27 A1',
    label: 'Acme Vista 27',
    modes: ['3840x2160@143.999', '3840x2160@59.997', '2560x1440@143.999', '1920x1080@240'],
    mode: '3840x2160@143.999',
    scale: 1.5,
  }),
  makeDisplay({
    name: 'HDMI-A-1',
    config_name: 'Nova Office 24 B2',
    description: 'Nova Office 24 B2',
    label: 'Nova Office 24',
    modes: ['1920x1200@59.95', '1920x1080@74.973'],
    mode: '1920x1200@59.95',
    position: [2560, 0],
    transform: '90',
    can_hdr: false,
    can_vrr: false,
  }),
  makeDisplay({ name: 'eDP-1', label: 'eDP-1', modes: ['2880x1800@120'], mode: '2880x1800@120', enabled: false, scale: 2 }),
]
