<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { useConfigStore } from '@/stores/config'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()
</script>

<template>
  <main class="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
    <div v-if="config.error && config.status === 'failed'" role="alert" class="flex max-w-xl flex-col gap-2">
      <h2 class="text-primary text-xl font-semibold">{{ t(`messages.${config.error.code}.title`) }}</h2>
      <p class="text-muted-foreground wrap-anywhere whitespace-pre-wrap">
        {{ t(`messages.${config.error.code}.body`, config.error.params) }}
      </p>
    </div>
    <p v-else role="status" class="text-muted-foreground">{{ t('app.loading') }}</p>
    <Button v-if="config.status === 'failed'" @click="config.load()">{{ t('app.retry') }}</Button>
  </main>
</template>
