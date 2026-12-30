<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { useConfigStore } from '@/stores/config'
import { useDisplaysStore } from '@/stores/displays'
import { useUiStore } from '@/stores/ui'
import { X } from '@lucide/vue'
import { useTimeoutFn } from '@vueuse/core'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const DURATION = 8000
const CARD =
  'bg-popover text-popover-foreground pointer-events-auto flex max-w-2xl items-center gap-3 rounded-lg border py-2 pr-2 pl-3.5 shadow-lg'

const { t } = useI18n()
const config = useConfigStore()
const displays = useDisplaysStore()
const ui = useUiStore()

const isHovered = ref(false)
const isFocused = ref(false)
const { start, stop } = useTimeoutFn(close, DURATION, { immediate: false })

watch([() => config.notice, isHovered, isFocused], ([notice]) => {
  stop()
  const isUrgent = notice?.kind === 'failed'
  if (notice && !isUrgent && !isHovered.value && !isFocused.value) start()
})

const leftover = computed(() => {
  const subject = config.leftover
  if (!subject) return ''
  if (subject.kind === 'setting') return t('notices.leftover', { path: subject.path.join('.') })
  return t('notices.leftover_files', { name: t(`transfer.name.${subject.kind}`) })
})

/** Keeps the buttons for waiting display changes free. */
const isRaised = computed(() => ui.activeSection === 'displays' && !ui.query.trim() && displays.waiting.length > 0)

const labels = computed(() => {
  if (!config.notice || !('labels' in config.notice)) return ''
  const { labels } = config.notice
  return typeof labels === 'string' ? t(`transfer.name.${labels}`) : labels.join(', ')
})

function close() {
  config.notice = null
  isHovered.value = false
  isFocused.value = false
}
</script>

<template>
  <!-- Always there, because screen readers only announce changes inside a known region. -->
  <div
    role="status"
    class="pointer-events-none fixed inset-x-0 z-40 flex flex-col items-center gap-2 px-4"
    :class="isRaised ? 'bottom-32' : 'bottom-5'"
  >
    <div v-if="config.leftover" data-notice :class="CARD">
      <span class="wrap-anywhere">{{ leftover }}</span>
      <Button size="sm" variant="outline" @click="config.clearLeftover()">{{ t('trial.back') }}</Button>
      <Button size="icon-sm" variant="ghost" :aria-label="t('app.close')" @click="config.forgetLeftover()">
        <X aria-hidden="true" />
      </Button>
    </div>
    <div
      v-if="config.notice"
      data-notice
      :class="CARD"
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
        {{ t(`notices.timed_out.${config.notice.subject}`) }}
      </span>
      <span v-else-if="config.notice.kind === 'exported'" class="wrap-anywhere">
        {{ t('notices.exported', { target: config.notice.target }) }}
      </span>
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
