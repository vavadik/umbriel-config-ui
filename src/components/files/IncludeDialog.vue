<script setup lang="ts">
import type { IncludeChange } from '@/bindings/IncludeChange'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { useChanges } from '@/lib/changes'
import { ipc } from '@/lib/ipc'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ChangesView from './ChangesView.vue'

const { t } = useI18n()
const isOpen = ref(false)
/** Stays while the dialog closes. */
const change = shallowRef<IncludeChange | null>(null)
const help = ref('')
const changes = useChanges(
  () => ipc.previewIncludes(change.value!),
  () => 'includes',
  () => (isOpen.value = false),
)

/** `text` says what the change means. */
function open(next: IncludeChange, text: string) {
  change.value = next
  help.value = text
  isOpen.value = true
  void changes.check()
}

/** Nothing may be closed while the files are written. */
function setOpen(next: boolean) {
  if (!changes.isApplying) isOpen.value = next
}

defineExpose({ open })
</script>

<template>
  <Dialog :open="isOpen" @update:open="setOpen">
    <DialogContent :show-close-button="false" class="flex max-h-[85vh] flex-col sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>{{ t('transfer.title.includes') }}</DialogTitle>
        <DialogDescription class="wrap-anywhere">{{ help }}</DialogDescription>
      </DialogHeader>
      <div class="-mx-4 flex min-h-0 flex-col gap-4 overflow-y-auto px-4 pb-1">
        <ChangesView :changes="changes" :same="t('transfer.sameIncludes')" />
      </div>
      <DialogFooter>
        <DialogClose as-child><Button variant="outline" :disabled="changes.isApplying">{{ t('app.close') }}</Button></DialogClose>
        <Button v-if="!changes.isNothing" :disabled="!changes.canApply" @click="changes.apply">{{ t('transfer.verb.includes') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
