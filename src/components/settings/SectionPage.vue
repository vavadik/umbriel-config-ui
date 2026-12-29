<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { blockedReason } from '@/lib/editable'
import type { Section } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import FilesPage from './FilesPage.vue'
import SettingsCard from './SettingsCard.vue'

const props = defineProps<{ section: Section; mismatchedLists: string[]; onlyChanged: boolean }>()
const { t } = useI18n()
const config = useConfigStore()

const jumpTargets = computed(() => {
  const cards = props.section.cards.filter((card) => card.title && !card.entry)
  return cards.length > 1 ? cards : []
})
const isMismatched = computed(() =>
  props.mismatchedLists.some((list) => props.section.topLevel.includes(list.split('.')[0]!)),
)

const hasLater = computed(() => {
  const state = config.state
  const settings = props.section.cards.flatMap((card) => card.settings)
  return !!state && settings.some((setting) => blockedReason(setting, state) === 'later')
})

function jumpTo(id: string) {
  document.getElementById(`card-${id}`)?.scrollIntoView({ block: 'start' })
}
</script>

<template>
  <h2 class="text-primary mb-3.5 text-xl font-semibold">
    {{ section.labelKey ? t(section.labelKey) : section.label }}
  </h2>
  <FilesPage v-if="section.id === 'files'" />
  <template v-else>
    <div v-if="jumpTargets.length" role="group" :aria-label="t('app.cards')" class="mb-6 flex flex-wrap gap-1">
      <Button v-for="card in jumpTargets" :key="card.id" size="sm" @click="jumpTo(card.id)">{{ card.title }}</Button>
    </div>
    <p v-if="isMismatched" role="note" class="border-warning mb-3 rounded-lg border px-3.5 py-3">
      {{ t('page.mismatch') }}
    </p>
    <p v-if="section.cards.length === 0" class="text-muted-foreground">
      {{ onlyChanged ? t('page.noChanges') : t('page.empty') }}
    </p>
    <p v-if="hasLater" role="note" class="text-muted-foreground mb-3">{{ t('page.later') }}</p>
    <div class="flex flex-col gap-2.5">
      <SettingsCard v-for="card in section.cards" :id="`card-${card.id}`" :key="card.id" :card="card" />
    </div>
  </template>
</template>
