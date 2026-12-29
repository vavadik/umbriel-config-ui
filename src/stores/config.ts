import type { ConfigState } from '@/bindings/ConfigState'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { buildSections } from '@/lib/sections'
import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'

export const useConfigStore = defineStore('config', () => {
  const status = ref<'loading' | 'ready' | 'failed'>('loading')
  /** True while newer settings are being read; the current ones stay visible. */
  const reloading = ref(false)
  const state = shallowRef<ConfigState | null>(null)
  const error = shallowRef<Failure | null>(null)
  const locale = ref('en')
  const sections = computed(() => (state.value ? buildSections(state.value, locale.value) : []))

  /** Something changed while the settings were being read. */
  let again = false

  async function load() {
    if (reloading.value) {
      again = true
      return
    }
    reloading.value = true
    if (status.value === 'failed') status.value = 'loading'
    try {
      state.value = await ipc.loadConfig()
      error.value = null
      status.value = 'ready'
    } catch (reason) {
      error.value = toFailure(reason)
      status.value = 'failed'
    } finally {
      reloading.value = false
      if (again) {
        again = false
        void load()
      }
    }
  }

  return { status, reloading, state, error, locale, sections, load }
})
