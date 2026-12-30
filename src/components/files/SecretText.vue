<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'

/** Someone may be watching the screen, so the text only appears after a click. */
defineProps<{ name: string; text: string }>()
const { t } = useI18n()
const isShown = ref(false)
const shown = useTemplateRef('shown')

async function show() {
  isShown.value = true
  await nextTick()
  // The button is gone, and the keyboard would start over at the top.
  shown.value?.focus()
}
</script>

<template>
  <code v-if="isShown" ref="shown" tabindex="-1" class="text-xs outline-none wrap-anywhere whitespace-pre-wrap">{{ text }}</code>
  <Button v-else size="sm" variant="outline" :aria-label="t('transfer.showValue', { name })" @click="show">
    {{ t('transfer.show') }}
  </Button>
</template>
