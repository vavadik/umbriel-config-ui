<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { useConfigStore } from '@/stores/config'
import { X } from '@lucide/vue'
import { useTimeoutFn } from '@vueuse/core'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const DURATION = 8000

const { t } = useI18n()
const config = useConfigStore()

const isHovered = ref(false)
const isFocused = ref(false)
const { start, stop } = useTimeoutFn(close, DURATION, { immediate: false })

watch([() => config.notice, isHovered, isFocused], ([notice]) => {
  stop()
  const isUrgent = notice?.kind === 'failed' || notice?.kind === 'leftover'
  if (notice && !isUrgent && !isHovered.value && !isFocused.value) start()
})

const leftover = computed(() => {
  if (config.notice?.kind !== 'leftover') return ''
  const { subject } = config.notice
  if (subject.kind === 'setting') return t('notices.leftover', { path: subject.path.join('.') })
  return t('notices.leftover_files', { name: t(`transfer.name.${subject.kind}`) })
})

const labels = computed(() => {
  if (!config.notice || !('labels' in config.notice)) return ''
  const { labels } = config.notice
  return typeof labels === 'string' ? t(`transfer.name.${labels}`) : labels.join(', ')
})

function close() {
  config.closeNotice()
  isHovered.value = false
  isFocused.value = false
}
</script>

<template>
  <!-- Always there, because screen readers only announce changes inside a known region. -->
  <div role="status" class="pointer-events-none fixed inset-x-0 bottom-5 z-40 flex justify-center px-4">
    <div
      v-if="config.notice"
      data-notice
      class="bg-popover text-popover-foreground pointer-events-auto flex max-w-2xl items-center gap-3 rounded-lg border py-2 pr-2 pl-3.5 shadow-lg"
      @pointerenter="isHovered = true"
      @pointerleave="isHovered = false"
      @focusin="isFocused = true"
      @focusout="isFocused = false"
    >
      <div v-if="config.notice.kind === 'failed'" class="wrap-anywhere">
        <p class="font-semibold">{{ t(`messages.${config.notice.failure.code}.title`) }}</p>
        <p>{{ t(`messages.${config.notice.failure.code}.body`, config.notice.failure.params) }}</p>
      </div>
      <span v-else-if="config.notice.kind === 'timed_out'">
        {{ t(config.notice.subject === 'setting' ? 'notices.timed_out' : 'notices.all_timed_out') }}
      </span>
      <span v-else-if="config.notice.kind === 'exported'" class="wrap-anywhere">
        {{ t('notices.exported', { target: config.notice.target }) }}
      </span>
      <template v-else-if="config.notice.kind === 'leftover'">
        <span class="wrap-anywhere">{{ leftover }}</span>
        <Button size="sm" variant="outline" @click="config.clearLeftover()">{{ t('trial.back') }}</Button>
      </template>
      <span v-else class="wrap-anywhere">
        {{ t(`notices.${config.notice.kind}`, { settings: labels }) }}
      </span>
      <Button
        v-if="config.notice.kind === 'saved' || config.notice.kind === 'not_applied'"
        size="sm"
        variant="outline"
        @click="config.undo()"
      >
        {{ t('app.undo') }}
      </Button>
      <Button size="icon-sm" variant="ghost" :aria-label="t('app.close')" @click="close"><X aria-hidden="true" /></Button>
    </div>
  </div>
</template>
