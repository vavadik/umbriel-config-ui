<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { ListEntry } from '@/bindings/ListEntry'
import WindowPicker from '@/components/rules/WindowPicker.vue'
import { Button } from '@/components/ui/button'
import { blockedList } from '@/lib/editable'
import { kindOf, placeFor, refOf } from '@/lib/entries'
import { isSame } from '@/lib/json'
import { useReorder } from '@/lib/reorder'
import type { Card, EntryList } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { useWindowsStore } from '@/stores/windows'
import { useDraftsStore } from '@/stores/drafts'
import { Plus } from '@lucide/vue'
import { useEventListener } from '@vueuse/core'
import { computed, nextTick, onMounted, reactive, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import DraftCard from './DraftCard.vue'
import EntryCard from './EntryCard.vue'
import type { MenuItem } from './EntryMenu.vue'

const props = defineProps<{ list: EntryList; title?: string | null }>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()
const windows = useWindowsStore()

const hasWindows = computed(() => props.list.schemaPath === 'window_rule')
const refresh = () => hasWindows.value && void windows.refresh()
onMounted(refresh)
// They may have opened or closed windows meanwhile.
useEventListener(window, 'focus', refresh)

const name = computed(() => t(`list.names.${kindOf(props.list.schemaPath)?.name ?? 'other'}`))
const blocked = computed(() => (config.state ? blockedList(props.list.list, config.state) : 'saving_off'))
const isBusy = computed(() => config.isListBusy(props.list.list))
const canChange = computed(() => !blocked.value && !isBusy.value)
const entries = computed(() => props.list.cards.flatMap((card) => card.entry ?? []))
const files = computed(() => config.state?.tree?.files ?? [])

/** Follows each entry when others come, go or move, so the open ones stay open. */
const keys = ref<number[]>([])
const open = reactive(new Set<number>())
let count = 0
watch(
  () => props.list.cards,
  (now, before = []) => {
    const left = before.map((card, index) => ({ card, key: keys.value[index]! }))
    const take = (match: (card: Card) => boolean) => {
      const at = left.findIndex(({ card }) => match(card))
      return at < 0 ? null : left.splice(at, 1)[0]!.key
    }
    const isUnchanged = (card: Card) => (other: Card) =>
      isSame(card.entry?.value ?? card.title, other.entry?.value ?? other.title)
    const found = now.map((card) => take(isUnchanged(card)))
    // Of the others, one that was edited is still at its place.
    keys.value = found.map((key) => key ?? (now.length === before.length ? take(() => true) : null) ?? ++count)
  },
  { immediate: true },
)

const items = useTemplateRef<HTMLElement[]>('items')
const { drag, edgeOf, handle } = useReorder(() => items.value ?? [], () => entries.value.map(refOf), move)

/** Null when the entry can't go there. */
function place(from: number, to: number) {
  return entries.value.length === props.list.cards.length ? placeFor(entries.value, files.value, from, to) : null
}

function move(from: number, to: number) {
  const target = place(from, to)
  if (!target) return
  const { beside, below } = target
  void config.saveList({ kind: 'move', entry: refOf(entries.value[from]!), beside: refOf(beside), below })
}

const dropNote = computed(() => {
  if (!drag.value) return null
  const { from, to } = drag.value
  const target = place(from, to)
  if (!target || target.beside.file === entries.value[from]!.file) return null
  return t('list.movesTo', { file: target.beside.file.split('/').at(-1) })
})

const isLocked = (entry: ListEntry) => entry.inline || !!files.value.find(({ path }) => path === entry.file)?.read_only

function menuOf(card: Card, index: number): MenuItem[] {
  const { entry } = card
  if (!canChange.value || !entry) return []
  const duplicate = { label: t('list.duplicate'), run: () => void startDraft(entry.value, entry) }
  if (isLocked(entry)) return [duplicate]
  return [
    duplicate,
    { label: t('list.up'), disabled: !place(index, index - 1), run: () => move(index, index - 1) },
    { label: t('list.down'), disabled: !place(index, index + 1), run: () => move(index, index + 1) },
    { label: t('list.delete'), run: () => void config.saveList({ kind: 'remove', entry: refOf(entry) }) },
  ]
}

const root = useTemplateRef<HTMLElement>('root')

async function startDraft(value: JsonValue = {}, original?: ListEntry) {
  drafts.add(props.list, value, original ? refOf(original) : null)
  await nextTick()
  const draft = [...(root.value?.querySelectorAll('[data-draft]') ?? [])].at(-1)
  draft?.scrollIntoView({ block: 'nearest' })
  draft?.querySelector<HTMLElement>('input, button')?.focus()
}
</script>

<template>
  <section ref="root" :aria-label="title ?? list.title">
    <h3 v-if="title" class="mb-2.5 text-lg font-semibold">{{ title }}</h3>
    <div v-if="blocked === 'mismatch'" role="note" class="border-warning mb-3 flex items-center gap-3 rounded-lg border px-3.5 py-3">
      <p class="flex-1">{{ t('list.mismatch') }}</p>
      <Button size="sm" variant="outline" @click="config.load()">{{ t('list.reload') }}</Button>
    </div>
    <p v-if="!list.cards.length && !drafts.of(list.list).length" class="text-muted-foreground mb-3">{{ t('list.empty') }}</p>
    <ul class="flex flex-col gap-2.5">
      <li
        v-for="(card, index) in list.cards"
        :id="`card-${card.id}`"
        :key="keys[index]"
        ref="items"
        data-entry-card
        class="relative"
        :class="[
          { 'opacity-50': drag?.from === index },
          edgeOf(index) && place(drag!.from, index) && 'before:bg-primary before:absolute before:inset-x-0 before:h-0.5',
          edgeOf(index) === 'above' ? 'before:-top-1.5' : 'before:-bottom-1.5',
        ]"
      >
        <EntryCard
          :list="list"
          :card="card"
          :index="index"
          :menu="menuOf(card, index)"
          :handle="canChange && entries.length > 1 && card.entry && !isLocked(card.entry) ? handle(index) : null"
          :drop-note="drag?.from === index ? dropNote : null"
          :open="open.has(keys[index]!)"
          @update:open="(isOpen) => (isOpen ? open.add(keys[index]!) : open.delete(keys[index]!))"
        />
      </li>
    </ul>
    <div class="mt-2.5 flex flex-col gap-2.5">
      <DraftCard v-for="draft in drafts.of(list.list)" :key="draft.id" :draft="draft" :name="name" />
      <div v-if="!blocked" class="flex gap-2">
        <Button size="sm" variant="outline" :disabled="isBusy" @click="startDraft()">
          <Plus aria-hidden="true" />{{ t('list.add', { name }) }}
        </Button>
        <WindowPicker v-if="hasWindows" :disabled="isBusy" @pick="(match) => startDraft({ match })" />
      </div>
    </div>
  </section>
</template>
