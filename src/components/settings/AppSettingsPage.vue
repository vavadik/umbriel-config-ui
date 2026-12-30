<script setup lang="ts">
import type { SmoothScrolling } from '@/bindings/SmoothScrolling'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'

const VARIABLE = 'WEBKIT_DISABLE_DMABUF_RENDERER'

const { t } = useI18n()
const config = useConfigStore()
const appVersion = shallowRef('')
const scrolling = shallowRef<SmoothScrolling | null>(null)
const failure = shallowRef<Failure | null>(null)

const isOn = computed(() => {
  const state = scrolling.value
  return !!state && (state.fixed ? state.active : state.saved)
})
const needsRestart = computed(() => {
  const state = scrolling.value
  return !!state && !state.fixed && state.saved !== state.active
})

const umbrielVersion = computed(() => {
  const schema = config.state?.schema
  return schema?.revision ?? schema?.version
})

async function run(action: () => Promise<SmoothScrolling | void>) {
  failure.value = null
  try {
    scrolling.value = (await action()) ?? scrolling.value
  } catch (reason) {
    failure.value = toFailure(reason)
  }
}

void run(ipc.smoothScrolling)
void ipc.appVersion().then((version) => (appVersion.value = version))
</script>

<template>
  <h2 class="text-primary mb-3.5 text-xl font-semibold">{{ t('appSettings.title') }}</h2>
  <p class="text-muted-foreground mb-3">{{ t('appSettings.help') }}</p>
  <div class="bg-card rounded-lg border px-3.5 py-3">
    <div class="flex items-center gap-5">
      <div class="min-w-0 flex-1">
        <div class="font-semibold">{{ t('appSettings.smoothScrolling') }}</div>
        <div class="text-muted-foreground">{{ t('appSettings.smoothScrollingHelp') }}</div>
        <div v-if="scrolling?.fixed" class="mt-1 wrap-anywhere">{{ t('appSettings.fixed', { variable: VARIABLE }) }}</div>
      </div>
      <Switch
        :model-value="isOn"
        :disabled="!scrolling || scrolling.fixed"
        :aria-label="t('appSettings.smoothScrolling')"
        @update:model-value="(on) => run(() => ipc.setSmoothScrolling(on))"
      />
    </div>
    <div v-if="needsRestart" role="status" class="mt-3 flex items-center gap-3 border-t pt-3">
      <span class="flex-1">{{ t('appSettings.needsRestart') }}</span>
      <Button size="sm" @click="run(ipc.restart)">{{ t('appSettings.restart') }}</Button>
    </div>
    <div v-if="failure" role="alert" class="mt-3 border-t pt-3 wrap-anywhere">
      <p class="font-semibold">{{ t(`messages.${failure.code}.title`) }}</p>
      <p>{{ t(`messages.${failure.code}.body`, failure.params) }}</p>
    </div>
  </div>
  <h3 class="mt-6 mb-2 font-semibold">{{ t('appSettings.versions') }}</h3>
  <p class="text-muted-foreground mb-3">{{ t('appSettings.versionsHelp') }}</p>
  <div class="bg-card rounded-lg border px-3.5 py-3 select-text">
    <div>{{ t('appSettings.appVersion', { version: appVersion }) }}</div>
    <div v-if="umbrielVersion">{{ t('appSettings.umbrielVersion', { version: umbrielVersion }) }}</div>
  </div>
</template>
