<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

/** Someone may be watching the screen, so the text only appears after a click. */
defineProps<{ name: string; text: string }>()
const { t } = useI18n()
const isShown = ref(false)
</script>

<template>
  <code v-if="isShown" class="text-xs wrap-anywhere whitespace-pre-wrap">{{ text }}</code>
  <Button v-else size="sm" variant="outline" :aria-label="t('transfer.showValue', { name })" @click="isShown = true">
    {{ t('transfer.show') }}
  </Button>
</template>
