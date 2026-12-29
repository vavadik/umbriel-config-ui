import type { AppMessage } from '@/bindings/AppMessage'
import type { ConfigState } from '@/bindings/ConfigState'
import { ipc } from '@/lib/ipc'
import { buildSections } from '@/lib/sections'
import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'

/** An `AppMessage`, or a failure that didn't come from the app's own code. */
type LoadError = AppMessage | { code: 'unexpected'; params: { detail: string } }

export const useConfigStore = defineStore('config', () => {
  const status = ref<'loading' | 'ready' | 'failed'>('loading')
  /** True while newer settings are being read; the current ones stay visible. */
  const reloading = ref(false)
  const state = shallowRef<ConfigState | null>(null)
  const error = shallowRef<LoadError | null>(null)
  const locale = ref('en')
  const sections = computed(() => (state.value ? buildSections(state.value, locale.value) : []))

  async function load() {
    if (reloading.value) return
    reloading.value = true
    if (status.value === 'failed') status.value = 'loading'
    try {
      state.value = await ipc.loadConfig()
      error.value = null
      status.value = 'ready'
    } catch (reason) {
      error.value = isAppMessage(reason) ? reason : { code: 'unexpected', params: { detail: String(reason) } }
      status.value = 'failed'
    } finally {
      reloading.value = false
    }
  }

  return { status, reloading, state, error, locale, sections, load }
})

function isAppMessage(reason: unknown): reason is AppMessage {
  return typeof reason === 'object' && reason !== null && 'code' in reason
}
