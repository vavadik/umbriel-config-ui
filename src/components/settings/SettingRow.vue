<script setup lang="ts">
import ValueControl from '@/components/controls/ValueControl.vue'
import { Badge } from '@/components/ui/badge'
import type { Setting } from '@/lib/sections'
import { useI18n } from 'vue-i18n'
import FileLabel from './FileLabel.vue'

defineProps<{ setting: Setting; showPath?: boolean }>()
const { t } = useI18n()
</script>

<template>
  <div class="flex items-center gap-5 py-2 max-[760px]:flex-wrap">
    <div class="min-w-0 flex-1 max-[760px]:basis-full">
      <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span class="font-semibold wrap-anywhere">{{ setting.description.label }}</span>
        <FileLabel v-if="setting.origin" :file="setting.origin.file" :line="setting.origin.line" />
        <Badge v-if="setting.overridden" variant="outline">{{ t('setting.overridden') }}</Badge>
        <Badge v-if="setting.needsRestart" variant="outline">{{ t('setting.afterRestart') }}</Badge>
        <Badge v-else-if="setting.description.restart" variant="outline">{{ t('setting.restart') }}</Badge>
      </div>
      <div class="text-muted-foreground">{{ setting.description.description ?? t('setting.noDescription') }}</div>
      <code v-if="showPath" class="text-muted-foreground text-xs wrap-anywhere">{{ setting.path.join('.') }}</code>
    </div>
    <ValueControl :setting="setting" disabled class="shrink-0" />
  </div>
</template>
