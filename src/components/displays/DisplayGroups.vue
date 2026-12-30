<script setup lang="ts">
import type { Display } from '@/bindings/Display'
import SettingRow from '@/components/settings/SettingRow.vue'
import SettingsCard from '@/components/settings/SettingsCard.vue'
import { Button } from '@/components/ui/button'
import { canFollow, GROUPS, groupOf, isImpossible, limitOf, modeParts } from '@/lib/displays'
import { isSamePath } from '@/lib/schema-path'
import { entryFields, type Card, type Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { COLLECTED, useDisplaysStore } from '@/stores/displays'
import { computed, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import ChoiceField from './ChoiceField.vue'
import DisplayBasics from './DisplayBasics.vue'

const props = defineProps<{ display: Display; onlyChanged: boolean }>()
const { t } = useI18n()
const config = useConfigStore()
const store = useDisplaysStore()

const section = computed(() => store.sectionFor(props.display))
const canAsk = computed(() => !section.value.exists && !!config.state?.can_save && canFollow(props.display, store.displays))
/** Monitors that can't be told apart, once there is a section for their name. */
const shared = computed(() => {
  if (!store.isShared(props.display)) return null
  const ports = store.sharing(props.display).map(({ name }) => name)
  return t('displays.shared', { ports: new Intl.ListFormat(config.locale).format(ports), section: section.value.name, port: ports[0]! })
})
const isByPort = computed(() => section.value.name.toLowerCase() === props.display.name.toLowerCase())

/** Also for a display that no file mentions yet. */
const settings = computed<Setting[]>(() => {
  const path = ['output', section.value.name]
  const cards = config.sections.flatMap(({ cards }) => cards)
  const card = cards.find((card) => isSamePath(card.path, path))
  if (card || !config.state) return card?.settings ?? []
  const list = { list: ['output'], schemaPath: 'output.<name>' }
  return entryFields(config.state, config.locale, list, { value: undefined, index: section.value.name })
})

const keyOf = (setting: Setting) => setting.path.slice(2).join('.')
const isWaiting = (setting: Setting) => COLLECTED.some((key) => key === keyOf(setting) && store.waitingFor(props.display, key))

const cards = computed<Card[]>(() =>
  [...GROUPS, { id: 'other', keys: [] as string[] }]
    .map(({ id, keys }) => {
      const place = (setting: Setting) => keys.indexOf(setting.path[2]!)
      return {
        id: `display-${id}`,
        path: [],
        title: t(`displays.groups.${id}`),
        schemaPath: '',
        settings: settings.value
          .filter((setting) => groupOf(keyOf(setting)) === id)
          .filter((setting) => !props.onlyChanged || setting.origin || isWaiting(setting))
          .sort((a, b) => place(a) - place(b)),
        lists: [],
        names: [],
        entry: null,
      }
    })
    .filter((card) => card.settings.length > 0),
)

const toggled = reactive(new Map<string, boolean>())
/** The rest is needed less often. */
const isOpen = (card: Card) =>
  toggled.get(card.id) ?? (props.onlyChanged || card.id === 'display-display' || card.id === 'display-color')

const values = computed(() =>
  Object.fromEntries(settings.value.map((setting) => [keyOf(setting), config.valueOf(setting)])),
)
const limit = (setting: Setting) => limitOf(keyOf(setting), props.display, values.value)
/** What the files say already can always be changed back. */
const isOff = (setting: Setting) => isImpossible(limit(setting)) && !setting.origin && !setting.overridden

/** Displays know nothing between 8 and 10. */
const bitDepths = (setting: Setting) =>
  [...new Set([8, 10, Number(config.valueOf(setting))])].map((bits) => ({ value: String(bits), label: t('displays.bits', { bits }) }))

const now = computed(() => {
  const { enabled, mode, hdr_active } = props.display
  const parts = enabled && mode ? modeParts(mode) : null
  if (!parts) return t(enabled ? 'displays.nowOn' : 'displays.nowOff')
  const resolution = parts.resolution.replace('x', ' × ')
  const picture = parts.rate ? t('displays.now', { resolution, rate: parts.rate }) : resolution
  return `${picture}, ${t(hdr_active ? 'displays.hdrOn' : 'displays.hdrOff')}`
})

function showIgnored() {
  document.getElementById(`card-output.${section.value.ignored}`)?.scrollIntoView({ block: 'center' })
}
</script>

<template>
  <section :aria-label="display.label" class="mt-5 flex flex-col gap-2.5">
    <div>
      <div class="flex flex-wrap items-baseline gap-x-2">
        <h3 class="text-base font-semibold wrap-anywhere">{{ display.label }}</h3>
        <span v-if="display.label !== display.name" class="text-muted-foreground">{{ display.name }}</span>
        <span data-now class="text-muted-foreground">{{ now }}</span>
      </div>
      <p v-if="!canAsk" class="text-muted-foreground wrap-anywhere">
        {{ shared ?? (isByPort ? t('displays.byPort', { port: display.name }) : t('displays.byMonitor')) }}
      </p>
      <p v-if="section.ignored" class="flex flex-wrap items-center gap-2">
        <span class="wrap-anywhere">{{ t('displays.ignored', { name: section.ignored }) }}</span>
        <Button size="xs" variant="outline" @click="showIgnored">{{ t('displays.showIgnored') }}</Button>
      </p>
    </div>
    <div v-if="canAsk" data-owner class="bg-card flex flex-wrap items-center gap-3 rounded-lg border px-3.5 py-2.5">
      <div class="min-w-60 flex-1">
        <p class="font-semibold">{{ t('displays.new') }}</p>
        <p class="text-muted-foreground">{{ t('displays.newHelp', { port: display.name }) }}</p>
      </div>
      <div role="group" :aria-label="t('displays.new')" class="flex flex-wrap gap-1">
        <Button
          v-for="choice in ['monitor', 'port'] as const"
          :key="choice"
          size="sm"
          :variant="store.choiceOf(display.name) === choice ? 'default' : 'outline'"
          :aria-pressed="store.choiceOf(display.name) === choice"
          @click="store.choose(display.name, choice)"
        >
          {{ t(`displays.follow.${choice}`) }}
        </Button>
      </div>
    </div>
    <p v-if="!cards.length" class="text-muted-foreground">{{ t('page.noChanges') }}</p>
    <SettingsCard
      v-for="card in cards"
      :key="card.id"
      :card="card"
      :open="isOpen(card)"
      @update:open="toggled.set(card.id, $event)"
    >
      <DisplayBasics v-if="card.id === 'display-display'" :key="display.name" :display="display" :settings="card.settings" />
      <template v-else>
        <SettingRow
          v-for="setting in card.settings"
          :key="setting.path.join('\n')"
          :setting="setting"
          :limit="limit(setting) ? t(`displays.limit.${limit(setting)}`) : undefined"
          :off="isOff(setting)"
        >
          <template v-if="keyOf(setting) === 'bit_depth'" #control="{ disabled }">
            <ChoiceField
              :label="setting.description.label"
              :value="String(config.valueOf(setting))"
              :choices="bitDepths(setting)"
              :disabled="disabled"
              @change="(value) => config.save(setting, { kind: 'set', value: Number(value) })"
            />
          </template>
        </SettingRow>
      </template>
    </SettingsCard>
  </section>
</template>
