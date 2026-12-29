<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { keybindText } from '@/lib/keybinds'
import { searchSettings } from '@/lib/search'
import type { Section, Setting } from '@/lib/sections'
import { useActionsStore } from '@/stores/actions'
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import SettingRow from './SettingRow.vue'

/** More rows than this make typing slow, and nobody reads that far. */
const LIMIT = 100

const props = defineProps<{ sections: Section[]; query: string }>()
const { t } = useI18n()

const actions = useActionsStore()
onMounted(actions.load)

/** People look for what a keybind does. */
function more({ path, value }: Setting): string {
  return path[0] === 'keybinds' ? keybindText(path[1]!, value as JsonValue, actions.actions) : ''
}

const results = computed(() => searchSettings(props.sections, props.query, more))
const total = computed(() => results.value.reduce((count, result) => count + result.settings.length, 0))
const visible = computed(() => {
  let left = LIMIT
  return results.value
    .map((result) => {
      const settings = result.settings.slice(0, left)
      left -= settings.length
      return { ...result, settings }
    })
    .filter((result) => result.settings.length > 0)
})
</script>

<template>
  <div role="status" class="text-muted-foreground">
    <p v-if="total === 0">{{ t('search.none', { query: query.trim() }) }}</p>
    <p v-else-if="total > LIMIT" class="mb-4">{{ t('search.limited', { shown: LIMIT, total }) }}</p>
  </div>
  <section v-for="{ section, settings } in visible" :key="section.id" class="mb-6">
    <h3 class="text-primary mb-2.5 text-lg font-semibold">
      {{ section.labelKey ? t(section.labelKey) : section.label }}
    </h3>
    <div class="bg-card rounded-lg border px-3.5 py-2">
      <SettingRow v-for="setting in settings" :key="setting.path.join('\n')" :setting="setting" show-path />
    </div>
  </section>
</template>
