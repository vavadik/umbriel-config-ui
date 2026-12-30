<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { isNamed } from '@/lib/names'
import { NAME } from '@/lib/schema-path'
import type { Card, EntryList, Section } from '@/lib/sections'
import { useDisplaysStore } from '@/stores/displays'
import { usePreferredReducedMotion } from '@vueuse/core'
import { computed, nextTick, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import DisplaysPage from '@/components/displays/DisplaysPage.vue'
import FilesPage from '@/components/files/FilesPage.vue'
import KeybindsPage from '@/components/keybinds/KeybindsPage.vue'
import ListPage from '@/components/lists/ListPage.vue'
import NamedEntries from '@/components/lists/NamedEntries.vue'
import SettingsCard from './SettingsCard.vue'

const props = defineProps<{ section: Section; onlyChanged: boolean }>()
const { t } = useI18n()
const motion = usePreferredReducedMotion()

/** A list inside something with a name, like the passes of a preset, belongs to that card. */
const isShown = (card: Card) =>
  card.schemaPath !== 'keybinds' &&
  (card.settings.length > 0 ||
    isNamed(card.schemaPath) ||
    card.lists.some((list) => list.schemaPath.includes(NAME)))

const displays = useDisplaysStore()
const isDisplays = computed(() => props.section.id === 'displays')
/** Without the displays there is nothing to draw, and the page is like any other. */
const hasDisplays = computed(() => isDisplays.value && displays.displays.length > 0)
const isReady = ref(!isDisplays.value || hasDisplays.value)
onMounted(async () => {
  if (isDisplays.value) await displays.refresh()
  isReady.value = true
})

/** Those of the connected displays are drawn in another way. */
const cards = computed(() => {
  if (!hasDisplays.value) return props.section.cards
  const others = new Set(displays.others)
  return props.section.cards.filter((card) => !isNamed(card.schemaPath) || others.has(card.path[1]!))
})

const hasKeybinds = computed(() => props.section.topLevel.includes('keybinds'))

/** The section's own name is enough for its only list. */
function titleOf(card: Card, list: EntryList): string | null {
  return props.section.cards.length > 1 || card.title ? (card.title ?? list.title) : null
}

const groups = computed(() => {
  const cards = props.section.cards.filter((card) => card.title && isShown(card))
  return cards.length > 1 ? cards : []
})
/** Cards the user opened or closed. */
const toggled = reactive(new Map<string, boolean>())

function isOpen(card: Card): boolean {
  return toggled.get(card.id) ?? true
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
  <template v-else-if="isReady">
    <DisplaysPage v-if="hasDisplays" :only-changed="onlyChanged">
      <h3 v-if="cards.some(isShown)" class="mt-6 text-base font-semibold">{{ t('displays.others') }}</h3>
      <div class="mt-2.5 flex flex-col gap-2.5">
        <SettingsCard
          v-for="card in cards.filter(isShown)"
          :id="`card-${card.id}`"
          :key="card.id"
          :card="card"
          :open="isOpen(card)"
          @update:open="toggled.set(card.id, $event)"
        />
        <template v-for="card in cards" :key="card.id">
          <NamedEntries v-for="names in card.names" :key="names.schemaPath" :names="names" />
        </template>
      </div>
    </DisplaysPage>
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
      <p v-if="!hasKeybinds && !section.cards.some((card) => isShown(card) || card.lists.length)" class="text-muted-foreground">
        {{ onlyChanged ? t('page.noChanges') : t('page.empty') }}
      </p>
      <KeybindsPage v-if="hasKeybinds" :section="section" class="mb-6" />
      <div class="flex flex-col gap-2.5">
        <SettingsCard
          v-for="card in section.cards.filter(isShown)"
          :id="`card-${card.id}`"
          :key="card.id"
          :card="card"
          :open="isOpen(card)"
          @update:open="toggled.set(card.id, $event)"
        />
        <template v-for="card in section.cards" :key="card.id">
          <template v-if="!isShown(card)">
            <ListPage v-for="list in card.lists" :key="list.list.join('.')" :list="list" :title="titleOf(card, list)" />
            <NamedEntries v-for="names in card.names" :key="names.schemaPath" :names="names" />
          </template>
        </template>
      </div>
    </template>
  </template>
</template>
