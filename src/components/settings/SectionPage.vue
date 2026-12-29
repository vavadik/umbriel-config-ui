<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { blockedReason } from '@/lib/editable'
import type { Card, Section } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { usePreferredReducedMotion } from '@vueuse/core'
import { computed, nextTick, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import FilesPage from './FilesPage.vue'
import SettingsCard from './SettingsCard.vue'

const props = defineProps<{ section: Section; mismatchedLists: string[]; onlyChanged: boolean }>()
const { t } = useI18n()
const config = useConfigStore()
const motion = usePreferredReducedMotion()

const groups = computed(() => {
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

/** Cards the user opened or closed. */
const toggled = reactive(new Map<string, boolean>())

/** List entries start closed, because there can be dozens. */
function isOpen(card: Card): boolean {
  return toggled.get(card.id) ?? !card.entry
}

async function toggle(card: Card) {
  toggled.set(card.id, !isOpen(card))
  if (!isOpen(card)) return
  await nextTick()
  const element = document.getElementById(`card-${card.id}`)
  // It has its full height only after the animation. Closing it meanwhile cancels that one.
  await Promise.allSettled(element?.getAnimations?.({ subtree: true }).map((animation) => animation.finished) ?? [])
  if (!isOpen(card)) return
  // Only moves when part of the card is out of view.
  element?.scrollIntoView({ block: 'nearest', behavior: motion.value === 'reduce' ? 'auto' : 'smooth' })
}
</script>

<template>
  <h2 class="text-primary mb-3.5 text-xl font-semibold">
    {{ section.labelKey ? t(section.labelKey) : section.label }}
  </h2>
  <FilesPage v-if="section.id === 'files'" />
  <template v-else>
    <div v-if="groups.length" role="group" :aria-label="t('app.cards')" class="mb-6 flex flex-wrap gap-1">
      <Button
        v-for="card in groups"
        :key="card.id"
        size="sm"
        :variant="isOpen(card) ? 'default' : 'outline'"
        :aria-expanded="isOpen(card)"
        :aria-controls="`card-${card.id}`"
        @click="toggle(card)"
      >
        {{ card.title }}
      </Button>
    </div>
    <p v-if="isMismatched" role="note" class="border-warning mb-3 rounded-lg border px-3.5 py-3">
      {{ t('page.mismatch') }}
    </p>
    <p v-if="section.cards.length === 0" class="text-muted-foreground">
      {{ onlyChanged ? t('page.noChanges') : t('page.empty') }}
    </p>
    <p v-if="hasLater" role="note" class="text-muted-foreground mb-3">{{ t('page.later') }}</p>
    <div class="flex flex-col gap-2.5">
      <SettingsCard
        v-for="card in section.cards"
        :id="`card-${card.id}`"
        :key="card.id"
        :card="card"
        :open="isOpen(card)"
        @update:open="toggled.set(card.id, $event)"
      />
    </div>
  </template>
</template>
