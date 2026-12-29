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
import { ipc } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore } from '@/stores/drafts'
import { onScopeDispose, ref } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()
const isAsking = ref(false)

const listener = ipc.onClose(async (keepOpen) => {
  if (drafts.drafts.length === 0) return void (await config.idle())
  keepOpen()
  isAsking.value = true
})
onScopeDispose(async () => (await listener)())

async function close() {
  await config.idle()
  await ipc.closeWindow()
}
</script>

<template>
  <AlertDialog v-model:open="isAsking">
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>{{ t('closing.title') }}</AlertDialogTitle>
        <AlertDialogDescription>{{ t('closing.body') }}</AlertDialogDescription>
      </AlertDialogHeader>
      <AlertDialogFooter>
        <AlertDialogCancel>{{ t('closing.keep') }}</AlertDialogCancel>
        <AlertDialogAction @click="close">{{ t('closing.discard') }}</AlertDialogAction>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
