<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { NameChange } from '@/bindings/NameChange'
import EntryMenu from '@/components/lists/EntryMenu.vue'
import FileLabel from '@/components/settings/FileLabel.vue'
import MessageBox from '@/components/settings/MessageBox.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { blockedReason, readOnlyReason } from '@/lib/editable'
import type { Failure } from '@/lib/ipc'
import { actionOf, isOff, spellingFor, tableOf, type Keybind } from '@/lib/keybinds'
import { placesOf } from '@/lib/names'
import type { Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { ChevronDown } from '@lucide/vue'
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ChordKeys from './ChordKeys.vue'
import KeybindForm from './KeybindForm.vue'
import KeybindSummary from './KeybindSummary.vue'

const props = defineProps<{
  keybind: Keybind
  setting: Setting
  keybinds: Keybind[]
  /** Opens a keybind. Not an event, because a renamed keybind has another row by then. */
  show: (chord: string) => void
}>()
const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()
const config = useConfigStore()

const path = computed(() => ['keybinds', props.keybind.chord])
const value = computed(() => config.valueOf(props.setting) as JsonValue)
const isBusy = computed(() => config.isNameBusy(path.value))
const blocked = computed(() => (config.state ? blockedReason(props.setting, config.state) : 'saving_off'))
const reason = computed(() => {
  const file = props.keybind.origin?.file.split('/').at(-1)
  return ['noctalia', 'permission', 'parent'].includes(blocked.value!) ? t(`setting.blocked.${blocked.value}`, { file }) : null
})

const marks = computed(() => {
  const { repeat, allow_when_locked, allow_when_inhibited, cooldown_ms, submap, release, action } = tableOf(value.value)
  return [
    actionOf(value.value).isRelease && t('keybinds.marks.onRelease'),
    action && release && t('keybinds.marks.alsoOnRelease'),
    repeat === false && t('keybinds.marks.noRepeat'),
    allow_when_locked && t('keybinds.marks.locked'),
    allow_when_inhibited && t('keybinds.marks.inhibited'),
    cooldown_ms && t('keybinds.marks.cooldown', { ms: cooldown_ms }),
    submap && t('keybinds.marks.submap', { submap }),
  ].filter((mark) => typeof mark === 'string')
})
const clash = computed(() => {
  const { clash } = props.keybind
  if (!clash) return null
  const winner = props.keybinds.find(({ chord }) => chord === clash.with)
  const key = clash.wins ? 'wins' : winner && isOff(winner) ? 'off' : 'loses'
  return t(`keybinds.clash.${key}`, { with: clash.with })
})

/** A keybind in a file of Noctalia stays there, and the main file turns it off. */
const isLocked = computed(() => {
  const { state } = config
  return !!state && placesOf(path.value, state).some(({ file }) => readOnlyReason(file, state))
})
const canRemove = computed(() => {
  const { state } = config
  if (!state?.can_save || !props.keybind.origin) return false
  if (isOff(props.keybind)) return !blocked.value
  return !isLocked.value || !readOnlyReason(state.config_path, state)
})

const failure = shallowRef<Failure | null>(null)
const error = computed(() => failure.value ?? config.errorOf(props.setting))

async function save(change: NameChange): Promise<boolean> {
  failure.value = await config.saveName(change)
  return !failure.value
}

const remove = () => save({ kind: 'remove', path: path.value })

async function rename(chord: string) {
  const to = spellingFor(props.keybinds, chord, config.modKey)
  if (to !== props.keybind.chord && (await save({ kind: 'rename', path: path.value, to }))) props.show(to)
}

function change(value: JsonValue) {
  failure.value = null
  void config.save(props.setting, { kind: 'set', value })
}
</script>

<template>
  <Collapsible v-model:open="open" :data-keybind="keybind.chord" class="scroll-mt-4 border-b last:border-b-0">
    <div class="flex items-center gap-2">
      <component
        :is="isOff(keybind) ? 'div' : CollapsibleTrigger"
        class="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1 py-2 text-left"
      >
        <ChordKeys :chord="keybind.chord" class="min-w-44" :class="{ 'opacity-60': keybind.clash && !keybind.clash.wins }" />
        <KeybindSummary v-if="!isOff(keybind)" :value="value" class="min-w-0 flex-1 basis-48" />
        <Badge v-if="clash" :variant="keybind.clash?.wins ? 'outline' : 'destructive'">{{ clash }}</Badge>
        <Badge v-for="mark in marks" :key="mark" variant="outline" class="text-muted-foreground">{{ mark }}</Badge>
      </component>
      <FileLabel v-if="keybind.origin" :file="keybind.origin.file" :line="keybind.origin.line" />
      <template v-if="isOff(keybind)">
        <Button v-if="canRemove" size="xs" variant="outline" :disabled="isBusy" @click="remove">
          {{ t('keybinds.removeLine') }}
        </Button>
      </template>
      <template v-else>
        <EntryMenu
          v-if="canRemove"
          :label="t('list.menu', { title: keybind.chord })"
          :items="[{ label: t(isLocked ? 'keybinds.turnOff' : 'list.delete'), disabled: isBusy, run: remove }]"
        />
        <!-- The row does the same for the keyboard. -->
        <button type="button" tabindex="-1" aria-hidden="true" class="shrink-0 cursor-pointer py-2" @click="open = !open">
          <ChevronDown class="text-muted-foreground size-4 transition-transform" :class="{ 'rotate-180': open }" />
        </button>
      </template>
    </div>
    <MessageBox v-if="error" :message="error" class="mb-2" />
    <CollapsibleContent
      class="motion-safe:data-[state=closed]:animate-collapsible-up motion-safe:data-[state=open]:animate-collapsible-down -mx-3.5 overflow-hidden"
    >
      <div class="px-3.5 pb-2 pl-8">
        <p v-if="reason" class="text-muted-foreground">{{ reason }}</p>
        <KeybindForm
          :chord="keybind.chord"
          :value="value"
          :keybinds="keybinds"
          :disabled="!!blocked || isBusy"
          @chord="rename"
          @value="change"
          @show="show"
        />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
