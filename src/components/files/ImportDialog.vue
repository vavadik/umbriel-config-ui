<script setup lang="ts">
import type { ImportChoice } from '@/bindings/ImportChoice'
import type { ImportOffer } from '@/bindings/ImportOffer'
import type { Source } from '@/bindings/Source'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { useChanges } from '@/lib/changes'
import { formatTime } from '@/lib/dates'
import { ipc, toFailure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { computed, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ChangesView from './ChangesView.vue'

/** They belong to one computer, or can do more than change how things look. */
const NOT_AT_FIRST = ['displays', 'advanced']

const { t } = useI18n()
const config = useConfigStore()

const isOpen = ref(false)
const step = ref<'choose' | 'check'>('choose')
/** Stays while the dialog closes. */
const offer = shallowRef<ImportOffer | null>(null)
const way = ref<'replace' | 'add'>('replace')
const displays = ref(false)
const chosen = reactive(new Set<string>())

const isRestore = computed(() => !offer.value?.manifest)
const kind = computed(() => (isRestore.value ? 'restore' : 'import'))

/** The parts of the file as the app shows them. */
const parts = computed(() => {
  const found = new Map<string, { id: string; label: string; keys: string[] }>()
  for (const key of offer.value?.sections ?? []) {
    const { section, sectionLabel } = config.placeOf([key])
    if (!found.has(section)) found.set(section, { id: section, label: sectionLabel, keys: [] })
    found.get(section)!.keys.push(key)
  }
  const order = config.sections.map(({ id }) => id)
  const rank = (id: string) => (order.includes(id) ? order.indexOf(id) : order.length)
  return [...found.values()].sort((a, b) => rank(a.id) - rank(b.id))
})
const choice = computed<ImportChoice>(() =>
  way.value === 'replace'
    ? { kind: 'replace', displays: displays.value }
    : { kind: 'add', sections: parts.value.filter(({ id }) => chosen.has(id)).flatMap(({ keys }) => keys) },
)
const canContinue = computed(() => way.value === 'replace' || chosen.size > 0)

const changes = useChanges(
  () => ipc.previewImport(offer.value!.id, choice.value),
  () => kind.value,
  () => (isOpen.value = false),
)
const verb = computed(() => (isRestore.value ? 'restore' : way.value))

async function open(source: Source) {
  try {
    offer.value = await config.ask(() => ipc.openSource(source))
  } catch (reason) {
    config.notice = { kind: 'failed', failure: toFailure(reason) }
    return
  }
  way.value = 'replace'
  displays.value = isRestore.value
  chosen.clear()
  parts.value.filter(({ id }) => !NOT_AT_FIRST.includes(id)).forEach(({ id }) => chosen.add(id))
  changes.forget()
  step.value = 'choose'
  isOpen.value = true
  if (isRestore.value) void check()
}

function check() {
  step.value = 'check'
  return changes.check()
}

function goBack() {
  changes.forget()
  step.value = 'choose'
}

function setDisplays(on: boolean) {
  displays.value = on
  if (step.value === 'check') void check()
}

/** Nothing may be closed or changed while the files are written. */
function setOpen(next: boolean) {
  if (!changes.isApplying) isOpen.value = next
}

defineExpose({ open })
</script>

<template>
  <Dialog :open="isOpen" @update:open="setOpen">
    <DialogContent :show-close-button="false" class="flex max-h-[85vh] flex-col sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>{{ t(`transfer.title.${kind}`) }}</DialogTitle>
        <DialogDescription>
          <template v-if="offer?.manifest">
            {{ t('transfer.from', { version: offer.manifest.umbriel_version, time: formatTime(offer.manifest.created) }) }}
          </template>
          <template v-else>{{ t('transfer.restoreHelp') }}</template>
        </DialogDescription>
      </DialogHeader>

      <div class="-mx-4 flex min-h-0 flex-col gap-4 overflow-y-auto px-4 pb-1">
        <template v-if="step === 'choose'">
          <p v-if="offer?.manifest?.left_out.length" class="wrap-anywhere">
            {{ t('transfer.leftOut', { names: offer.manifest.left_out.join(', ') }) }}
          </p>
          <div role="radiogroup" :aria-label="t('transfer.way')" class="flex flex-col gap-4">
            <div v-for="other in ['replace', 'add'] as const" :key="other">
              <label class="flex items-start gap-2" :class="other === 'add' && !offer?.can_add ? 'opacity-50' : 'cursor-pointer'">
                <input
                  v-model="way"
                  type="radio"
                  name="way"
                  :value="other"
                  :disabled="other === 'add' && !offer?.can_add"
                  :aria-label="t(`transfer.ways.${other}`)"
                  class="accent-primary mt-0.5 size-4 shrink-0 cursor-[inherit]"
                >
                <span>
                  <span class="block font-semibold">{{ t(`transfer.ways.${other}`) }}</span>
                  <span class="text-muted-foreground block">{{ t(`transfer.waysHelp.${other === 'replace' && displays ? 'replaceAll' : other}`) }}</span>
                </span>
              </label>
            </div>
          </div>
          <div v-if="way === 'add'" role="group" :aria-label="t('transfer.parts')" class="flex flex-wrap gap-x-5 gap-y-1.5 pl-6">
            <label v-for="part in parts" :key="part.id" class="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                class="accent-primary size-4 cursor-pointer"
                :aria-label="part.label"
                :checked="chosen.has(part.id)"
                @change="($event.target as HTMLInputElement).checked ? chosen.add(part.id) : chosen.delete(part.id)"
              >
              {{ part.label }}
            </label>
          </div>
        </template>

        <label
          v-if="way === 'replace' && (isRestore || step === 'choose')"
          class="flex cursor-pointer items-center gap-2"
          :class="{ 'pl-6': !isRestore }"
        >
          <input
            type="checkbox"
            class="accent-primary size-4 cursor-pointer"
            :aria-label="t('transfer.displays')"
            :checked="displays"
            :disabled="changes.isApplying"
            @change="setDisplays(($event.target as HTMLInputElement).checked)"
          >
          {{ t('transfer.displays') }}
        </label>

        <ChangesView v-if="step === 'check'" :changes="changes" :same="t(isRestore ? 'transfer.sameBackup' : 'transfer.same')" />
      </div>

      <DialogFooter>
        <DialogClose as-child><Button variant="outline" :disabled="changes.isApplying">{{ t('app.close') }}</Button></DialogClose>
        <Button v-if="step === 'choose'" :disabled="!canContinue" @click="check()">{{ t('transfer.continue') }}</Button>
        <template v-else>
          <Button v-if="!isRestore" variant="outline" :disabled="changes.isApplying" @click="goBack">{{ t('transfer.back') }}</Button>
          <Button v-if="!changes.isNothing" :disabled="!changes.canApply" @click="changes.apply">{{ t(`transfer.verb.${verb}`) }}</Button>
        </template>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
