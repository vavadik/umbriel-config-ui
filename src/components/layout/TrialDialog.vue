<script setup lang="ts">
import type { TrialSubject } from '@/bindings/TrialSubject'
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { useConfigStore } from '@/stores/config'
import { useIntervalFn } from '@vueuse/core'
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

/** Hearing every second would drown out everything else. */
const ANNOUNCED = [10, 5]

const { t } = useI18n()
const config = useConfigStore()

// Only for show. Rust decides when the time is up.
const left = ref(0)
const announced = ref(0)
const isDeciding = ref(false)
/** Stays while the dialog closes. */
const subject = ref<TrialSubject['kind']>('setting')
const { pause, resume } = useIntervalFn(
  () => {
    left.value = Math.max(0, left.value - 1)
    if (ANNOUNCED.includes(left.value)) announced.value = left.value
  },
  1000,
  { immediate: false },
)

watch(
  () => config.trial,
  (trial) => {
    pause()
    isDeciding.value = false
    if (!trial) return
    subject.value = trial.subject.kind
    left.value = announced.value = trial.seconds
    resume()
  },
)

function decide(action: () => Promise<void>) {
  if (isDeciding.value) return
  isDeciding.value = true
  void action()
}
</script>

<template>
  <!-- Focus starts on Cancel, so pressing Enter on a display that shows nothing goes back. -->
  <AlertDialog :open="!!config.trial" @update:open="(open) => open || decide(config.revertTrial)">
    <AlertDialogContent @pointer-down-outside="decide(config.revertTrial)">
      <AlertDialogHeader>
        <AlertDialogTitle>{{ t(`trial.title.${subject}`) }}</AlertDialogTitle>
        <AlertDialogDescription>{{ t(subject === 'setting' ? 'trial.help' : 'trial.helpFiles') }}</AlertDialogDescription>
      </AlertDialogHeader>
      <p aria-hidden="true" class="tabular-nums">{{ t('trial.left', left) }}</p>
      <p role="status" class="sr-only">{{ t('trial.left', announced) }}</p>
      <AlertDialogFooter>
        <AlertDialogCancel :disabled="isDeciding">{{ t('trial.back') }}</AlertDialogCancel>
        <Button :disabled="isDeciding" @click="decide(config.keepTrial)">{{ t('trial.keep') }}</Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
