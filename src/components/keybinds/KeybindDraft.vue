<script setup lang="ts">
import MessageBox from '@/components/settings/MessageBox.vue'
import { Button } from '@/components/ui/button'
import { isComplete, spellingFor, takenBy, type Keybind } from '@/lib/keybinds'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore, type Draft } from '@/stores/drafts'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import KeybindForm from './KeybindForm.vue'

const props = defineProps<{
  draft: Draft
  keybinds: Keybind[]
  /** Opens a keybind. Not an event, because the draft is gone once it is added. */
  show: (chord: string) => void
}>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()

const chord = computed(() => props.draft.names![0]!)
const lacking = computed(() =>
  [!chord.value && t('keybinds.keys'), !isComplete(props.draft.value) && t('keybinds.action')].filter(Boolean),
)
const canAdd = computed(
  () => !lacking.value.length && !props.draft.isSaving && !takenBy(props.keybinds, chord.value, config.modKey),
)

async function add() {
  const spelling = spellingFor(props.keybinds, chord.value, config.modKey)
  drafts.setName(props.draft.id, 0, spelling)
  if (await drafts.save(props.draft.id)) props.show(spelling)
}
</script>

<template>
  <div data-draft role="group" :aria-label="t('keybinds.new')" class="bg-card border-primary scroll-mt-4 rounded-lg border px-3.5 py-3">
    <p class="mb-1 text-base font-semibold">{{ t('keybinds.new') }}</p>
    <KeybindForm
      :chord="chord"
      :value="draft.value"
      :keybinds="keybinds"
      :disabled="draft.isSaving"
      is-draft
      @chord="(text) => drafts.setName(draft.id, 0, text)"
      @value="(value) => drafts.setValue(draft.id, value)"
      @show="show"
    />
    <MessageBox v-if="draft.failure" :message="draft.failure" class="mt-2" />
    <div class="mt-3 flex items-center justify-end gap-2">
      <span v-if="lacking.length" class="text-muted-foreground mr-auto">
        {{ t('list.missing', { fields: lacking.join(', ') }) }}
      </span>
      <Button size="sm" variant="outline" :disabled="draft.isSaving" @click="drafts.cancel(draft.id)">
        {{ t('list.cancel') }}
      </Button>
      <Button size="sm" :disabled="!canAdd" @click="add">{{ t('list.save') }}</Button>
    </div>
  </div>
</template>
