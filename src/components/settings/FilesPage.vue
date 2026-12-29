<script setup lang="ts">
import { Badge } from '@/components/ui/badge'
import { useConfigStore } from '@/stores/config'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()
</script>

<template>
  <p v-if="!config.state?.tree" class="text-muted-foreground">{{ t('files.unknown') }}</p>
  <template v-else>
    <p class="text-muted-foreground mb-3">{{ t('files.help') }}</p>
    <ol class="bg-card rounded-lg border px-3.5 py-1">
      <li v-for="file in config.state.tree.files" :key="file.path" class="flex flex-wrap items-center gap-2 py-2">
        <code class="mr-auto wrap-anywhere">{{ file.path }}</code>
        <Badge v-if="!file.exists" variant="outline" class="border-warning">{{ t('files.missing') }}</Badge>
        <Badge v-if="file.optional" variant="outline">{{ t('files.optional') }}</Badge>
        <Badge variant="secondary">{{ t(`files.owner.${file.owner}`) }}</Badge>
      </li>
    </ol>
  </template>
</template>
