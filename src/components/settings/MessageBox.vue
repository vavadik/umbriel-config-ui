<script setup lang="ts">
import type { Failure } from '@/lib/ipc'
import { useI18n } from 'vue-i18n'

defineProps<{ message: Failure }>()
const { t } = useI18n()
</script>

<template>
  <div role="alert" class="border-destructive rounded-md border px-2.5 py-1.5 wrap-anywhere">
    <p class="font-semibold">{{ t(`messages.${message.code}.title`) }}</p>
    <p>{{ t(`messages.${message.code}.body`, message.params) }}</p>
  </div>
</template>
