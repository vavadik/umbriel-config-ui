<script setup lang="ts">
import ValueControl from '@/components/controls/ValueControl.vue'
import { Badge } from '@/components/ui/badge'
import { NAME } from '@/lib/schema-path'
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import FileLabel from './FileLabel.vue'

const props = defineProps<{ setting: Setting; showPath?: boolean }>()
const { t } = useI18n()

const help = computed(() => {
  const { schemaPath, description } = props.setting
  // The user chose the name of a keybind, so there is nothing to describe.
  return description.description ?? (schemaPath.endsWith(NAME) ? null : t('setting.noDescription'))
})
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
      <div v-if="help" class="text-muted-foreground">{{ help }}</div>
      <code v-if="showPath" class="text-muted-foreground text-xs wrap-anywhere">{{ setting.path.join('.') }}</code>
    </div>
    <ValueControl :setting="setting" disabled class="shrink-0" />
  </div>
</template>
