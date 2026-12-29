<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { chordKey, parseChord, writeChord } from '@/lib/chord'
import { groupsOf, keybindsOf, keybindText, type KeybindGroup } from '@/lib/keybinds'
import type { Section } from '@/lib/sections'
import { useActionsStore } from '@/stores/actions'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore } from '@/stores/drafts'
import { Keyboard, Plus } from '@lucide/vue'
import { computed, nextTick, onMounted, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ChordKeys from './ChordKeys.vue'
import KeybindDraft from './KeybindDraft.vue'
import KeybindRow from './KeybindRow.vue'
import RecordDialog from './RecordDialog.vue'

const props = defineProps<{ section: Section }>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()
const actions = useActionsStore()
onMounted(actions.load)

const NAMES = { path: ['keybinds'], schemaPath: 'keybinds.<name>' }

const keybinds = computed(() => (config.state ? keybindsOf(config.state) : []))
const settings = computed(() => {
  const card = props.section.cards.find((card) => card.schemaPath === 'keybinds')
  return new Map(card?.settings.map((setting) => [setting.path[1]!, setting]))
})

const query = ref('')
const isRecording = ref(false)
/** Keys to look for, in every submap. */
const pressed = ref<string | null>(null)
const withoutSubmap = (text: string) => {
  const chord = parseChord(text)
  return chordKey(chord ? writeChord({ ...chord, submap: '' }, config.modKey) : text, config.modKey)
}
const found = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean)
  const key = pressed.value && withoutSubmap(pressed.value)
  return keybinds.value.filter(({ chord, value }) => {
    if (key && withoutSubmap(chord) !== key) return false
    const text = keybindText(chord, value, actions.actions).toLowerCase()
    return words.every((word) => text.includes(word))
  })
})
const groups = computed(() => groupsOf(found.value, actions.actions))
const titleOf = ({ kind, name }: KeybindGroup) => (kind === 'action' ? name : t(`keybinds.groups.${kind}`, { name }))

const root = useTemplateRef<HTMLElement>('root')
/** Only one is open, because a form for each of hundreds would be slow. */
const open = ref<string | null>(null)

function find(chord: string) {
  isRecording.value = false
  query.value = ''
  pressed.value = chord
}

async function show(chord: string) {
  query.value = ''
  pressed.value = null
  open.value = chord
  await nextTick()
  const rows = [...(root.value?.querySelectorAll<HTMLElement>('[data-keybind]') ?? [])]
  const row = rows.find((row) => row.dataset.keybind === chord)
  // Its form opens below it, and the notice covers the bottom of the page.
  row?.scrollIntoView?.({ block: 'center' })
  row?.querySelector<HTMLElement>('[aria-expanded]')?.focus()
}

async function start(chord = '') {
  const id = drafts.addNamed(NAMES)
  if (chord) drafts.setName(id, 0, chord)
  await nextTick()
  const draft = [...(root.value?.querySelectorAll('[data-draft]') ?? [])].at(-1)
  draft?.scrollIntoView?.({ block: 'nearest' })
  draft?.querySelector<HTMLElement>('input')?.focus()
}
</script>

<template>
  <div ref="root" class="flex flex-col gap-4">
    <div class="flex flex-wrap items-center gap-2">
      <Input v-model="query" :aria-label="t('keybinds.filter')" :placeholder="t('keybinds.filter')" class="min-w-48 flex-1" />
      <Button size="sm" variant="outline" @click="isRecording = true">
        <Keyboard aria-hidden="true" />{{ t('keybinds.press') }}
      </Button>
      <Button v-if="config.state?.can_save" size="sm" @click="start()">
        <Plus aria-hidden="true" />{{ t('keybinds.add') }}
      </Button>
    </div>
    <div v-if="pressed" role="status" class="flex flex-wrap items-center gap-2">
      <span>{{ t(found.length ? 'keybinds.showing' : 'keybinds.unused') }}</span>
      <ChordKeys :chord="pressed" />
      <Button size="sm" variant="outline" @click="pressed = null">{{ t('keybinds.showAll') }}</Button>
      <Button v-if="!found.length && config.state?.can_save" size="sm" @click="start(pressed)">
        {{ t('keybinds.addPressed', { chord: pressed }) }}
      </Button>
    </div>
    <p v-else-if="!found.length" role="status" class="text-muted-foreground">
      {{ t(keybinds.length ? 'keybinds.none' : 'list.empty') }}
    </p>
    <KeybindDraft
      v-for="draft in drafts.namedOf(NAMES)"
      :key="draft.id"
      :draft="draft"
      :keybinds="keybinds"
      :show="show"
    />
    <section v-for="group in groups" :key="`${group.kind} ${group.name}`">
      <h3 class="mb-1.5 text-base font-semibold">{{ titleOf(group) }}</h3>
      <div class="bg-card rounded-lg border px-3.5">
        <template v-for="keybind in group.keybinds" :key="keybind.chord">
          <KeybindRow
            v-if="settings.has(keybind.chord)"
            :keybind="keybind"
            :setting="settings.get(keybind.chord)!"
            :keybinds="keybinds"
            :show="show"
            :open="open === keybind.chord"
            @update:open="(isOpen) => (open = isOpen ? keybind.chord : null)"
          />
        </template>
      </div>
    </section>
    <RecordDialog v-model:open="isRecording" :mod-key="config.modKey" @record="find" />
  </div>
</template>
