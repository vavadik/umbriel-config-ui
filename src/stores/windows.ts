import type { OpenWindow } from '@/bindings/OpenWindow'
import { ipc } from '@/lib/ipc'
import { countMatches } from '@/lib/matching'
import { defineStore } from 'pinia'
import { shallowRef } from 'vue'
import { useConfigStore } from './config'

/** The open windows, only to help with writing rules. They are never stored or logged. */
export const useWindowsStore = defineStore('windows', () => {
  const config = useConfigStore()
  const windows = shallowRef<OpenWindow[] | null>(null)

  async function refresh() {
    const [now] = await Promise.all([ipc.listWindows().catch(() => null), config.readDisplays()])
    windows.value = now
  }

  /** Null when the windows are unknown, or a pattern isn't valid. */
  const count = (match: unknown) => (windows.value ? countMatches(match, windows.value, config.displays) : null)

  return { windows, refresh, count }
})
