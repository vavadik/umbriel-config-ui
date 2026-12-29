<script setup lang="ts">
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
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()

/** Keeps its text while it closes. */
const isLayer = ref(false)
watch(() => config.question, (question) => question && (isLayer.value = question.list === 'layer_rule'))
const kind = computed(() => (isLayer.value ? 'layer' : 'window'))
</script>

<template>
  <!-- Focus starts on Cancel. -->
  <AlertDialog :open="!!config.question" @update:open="(open) => open || config.question?.answer(false)">
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>{{ t(`rules.ask.${kind}`) }}</AlertDialogTitle>
        <AlertDialogDescription>{{ t('rules.ask.help') }}</AlertDialogDescription>
      </AlertDialogHeader>
      <AlertDialogFooter>
        <AlertDialogCancel>{{ t('list.cancel') }}</AlertDialogCancel>
        <!-- Not AlertDialogAction: that closes first, which means no. -->
        <Button @click="config.question?.answer(true)">{{ t(`rules.ask.${kind}Yes`) }}</Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
