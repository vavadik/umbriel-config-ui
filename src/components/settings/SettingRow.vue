<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import ValueControl from '@/components/controls/ValueControl.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { blockedReason } from '@/lib/editable'
import { NAME } from '@/lib/schema-path'
import type { Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import FileLabel from './FileLabel.vue'
import ResetButton from './ResetButton.vue'

const props = defineProps<{ setting: Setting; showPath?: boolean }>()
const { t } = useI18n()
const config = useConfigStore()

const help = computed(() => {
  const { schemaPath, description } = props.setting
  // The user chose the name of a keybind, so there is nothing to describe.
  return description.description ?? (schemaPath.endsWith(NAME) ? null : t('setting.noDescription'))
})
const blocked = computed(() => (config.state ? blockedReason(props.setting, config.state) : 'saving_off'))
/** The page already explains the other reasons once, except in the search results. */
const reason = computed(() => {
  const shown = ['noctalia', 'permission', 'parent', ...(props.showPath ? ['later'] : [])]
  const file = props.setting.origin?.file.split('/').at(-1)
  return blocked.value && shown.includes(blocked.value) ? t(`setting.blocked.${blocked.value}`, { file }) : null
})
const error = computed(() => config.errorOf(props.setting))

function change(value: unknown) {
  void config.save(props.setting, value === null ? { kind: 'reset' } : { kind: 'set', value: value as JsonValue })
}
</script>

<template>
  <div class="py-2">
    <div class="flex items-center gap-5 max-[760px]:flex-wrap">
      <div class="min-w-0 flex-1 max-[760px]:basis-full">
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span class="font-semibold wrap-anywhere">{{ setting.description.label }}</span>
          <FileLabel v-if="setting.origin" :file="setting.origin.file" :line="setting.origin.line" />
          <ResetButton v-if="setting.origin && !blocked" :setting="setting" />
          <template v-if="setting.overridden">
            <Badge variant="outline">{{ t('setting.overridden') }}</Badge>
            <Button size="xs" variant="ghost" class="-my-0.5" @click="config.clearOverride(setting)">
              {{ t('setting.clear') }}
            </Button>
          </template>
          <Badge v-if="setting.needsRestart" variant="outline">{{ t('setting.afterRestart') }}</Badge>
          <Badge v-else-if="setting.description.restart" variant="outline">{{ t('setting.restart') }}</Badge>
        </div>
        <div v-if="help" class="text-muted-foreground">{{ help }}</div>
        <div v-if="reason">{{ reason }}</div>
        <code v-if="showPath" class="text-muted-foreground text-xs wrap-anywhere">{{ setting.path.join('.') }}</code>
      </div>
      <ValueControl
        :setting="setting"
        :value="config.valueOf(setting)"
        :disabled="!!blocked"
        class="shrink-0"
        @change="change"
        @toml="(text) => config.save(setting, { kind: 'set_toml', value: text })"
      />
    </div>
    <div v-if="error" role="alert" class="border-destructive mt-2 rounded-md border px-2.5 py-1.5 wrap-anywhere">
      <p class="font-semibold">{{ t(`messages.${error.code}.title`) }}</p>
      <p>{{ t(`messages.${error.code}.body`, error.params) }}</p>
    </div>
  </div>
</template>
