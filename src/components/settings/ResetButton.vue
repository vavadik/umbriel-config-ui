<script setup lang="ts">
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import type { Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; /** Used instead of saving a reset. */ run?: () => void }>()
const { t } = useI18n()
const config = useConfigStore()

const isAsking = ref(false)
const files = computed(() => {
  const origin = props.setting.origin
  return origin ? [origin.file, ...origin.also_in] : []
})

/** Asks first when several files lose their value. */
function start() {
  if (files.value.length > 1) isAsking.value = true
  else reset()
}

defineExpose({ start })

function reset() {
  if (props.run) props.run()
  else void config.save(props.setting, { kind: 'reset' })
}
</script>

<template>
  <!-- Taller than the text beside it, and the margin keeps that from making the row taller. -->
  <Button size="xs" variant="ghost" class="-my-0.5" @click="start">
    {{ t('setting.reset') }}
  </Button>
  <AlertDialog v-model:open="isAsking">
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>{{ t('setting.resetTitle', { setting: setting.description.label }) }}</AlertDialogTitle>
        <AlertDialogDescription>{{ t('setting.resetHelp') }}</AlertDialogDescription>
      </AlertDialogHeader>
      <ul>
        <li v-for="file in files" :key="file" class="font-mono text-xs wrap-anywhere">{{ file }}</li>
      </ul>
      <AlertDialogFooter>
        <AlertDialogCancel>{{ t('setting.cancel') }}</AlertDialogCancel>
        <AlertDialogAction @click="reset">{{ t('setting.reset') }}</AlertDialogAction>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
