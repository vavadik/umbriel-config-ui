<script setup lang="ts">
import type { Action } from '@/bindings/Action'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import ValueControl from '@/components/controls/ValueControl.vue'
import NamedLabel from '@/components/lists/NamedLabel.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { blockedReason } from '@/lib/editable'
import { isNamed } from '@/lib/names'
import { NAME } from '@/lib/schema-path'
import type { Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore } from '@/stores/drafts'
import { computed, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FileLabel from './FileLabel.vue'
import MessageBox from './MessageBox.vue'
import ResetButton from './ResetButton.vue'

const props = defineProps<{
  setting: Setting
  showPath?: boolean
  /** For a field of a list entry. */
  removable?: boolean
  /** Why it changes nothing right now. */
  limit?: string
  /** It can't be used at all. */
  off?: boolean
  badges?: string[]
  /** Used instead of saving a reset. Null when there is nothing to reset. */
  reset?: (() => void) | null
}>()
/** Replaces the usual control. */
defineSlots<{ control?: (props: { disabled: boolean }) => unknown }>()
const emit = defineEmits<{ remove: [] }>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()

const help = computed(() => {
  const { schemaPath, description } = props.setting
  // The user chose the name of a keybind, so there is nothing to describe.
  return description.description ?? (schemaPath.endsWith(NAME) ? null : t('setting.noDescription'))
})
const isDraft = computed(() => props.setting.draft !== null)
const blocked = computed(() => {
  if (isDraft.value) return null
  return config.state ? blockedReason(props.setting, config.state) : 'saving_off'
})
/** While entries move or change their names, a change could hit another one. */
const isBusy = computed(() => {
  const { entry, path } = props.setting
  return entry ? config.isListBusy(entry.list) : config.isNameBusy(path)
})
/** The page already explains the other reasons once, except in the search results. */
const reason = computed(() => {
  // A list entry says it once for all its rows.
  if (props.setting.entry && !props.showPath) return null
  const shown = ['noctalia', 'permission', 'parent', 'inline', ...(props.showPath ? ['later'] : [])]
  const file = props.setting.origin?.file.split('/').at(-1)
  return blocked.value && shown.includes(blocked.value) ? t(`setting.blocked.${blocked.value}`, { file }) : null
})
const isDisabled = computed(() => !!blocked.value || isBusy.value || !!props.off)
const error = computed(() => config.errorOf(props.setting))

const value = computed(() => (isDraft.value ? (props.setting.value ?? props.setting.option.default) : config.valueOf(props.setting)))

function save(action: Action) {
  if (isDraft.value) drafts.change(props.setting, action)
  else void config.save(props.setting, action)
}

const resetButton = useTemplateRef('resetButton')

function change(value: unknown) {
  if (value === null && resetButton.value) return resetButton.value.start()
  save(value === null ? { kind: 'reset' } : { kind: 'set', value: value as JsonValue })
}

function remove() {
  if (props.setting.value !== null) save({ kind: 'reset' })
  emit('remove')
}
</script>

<template>
  <div data-setting class="py-2">
    <div class="flex items-center gap-5 max-[760px]:flex-wrap">
      <div class="min-w-0 flex-1 max-[760px]:basis-full">
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
          <NamedLabel v-if="isNamed(setting.schemaPath)" :path="setting.path" :schema-path="setting.schemaPath">
            <span class="font-semibold wrap-anywhere">{{ setting.description.label }}</span>
          </NamedLabel>
          <span v-else class="font-semibold wrap-anywhere">{{ setting.description.label }}</span>
          <FileLabel v-if="setting.origin" :file="setting.origin.file" :line="setting.origin.line" />
          <ResetButton v-if="setting.origin && !blocked && reset !== null" ref="resetButton" :setting="setting" :run="reset" />
          <Badge v-for="badge in badges" :key="badge" variant="outline">{{ badge }}</Badge>
          <Button v-if="removable" size="xs" variant="ghost" class="-my-0.5" @click="remove">
            {{ t('list.removeSetting') }}
          </Button>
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
        <div v-if="limit" data-limit>{{ limit }}</div>
        <div v-if="reason">{{ reason }}</div>
        <code v-if="showPath" class="text-muted-foreground text-xs wrap-anywhere">{{ setting.path.join('.') }}</code>
      </div>
      <div v-if="$slots.control" class="shrink-0"><slot name="control" :disabled="isDisabled" /></div>
      <ValueControl
        v-else
        :setting="setting"
        :value="value"
        :disabled="isDisabled"
        class="shrink-0"
        @change="change"
        @toml="(text) => save({ kind: 'set_toml', value: text })"
      />
    </div>
    <MessageBox v-if="error" :message="error" class="mt-2" />
  </div>
</template>
