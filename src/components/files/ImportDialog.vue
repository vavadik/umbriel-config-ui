<script setup lang="ts">
import type { ImportChoice } from '@/bindings/ImportChoice'
import type { ImportOffer } from '@/bindings/ImportOffer'
import type { Preview } from '@/bindings/Preview'
import type { Source } from '@/bindings/Source'
import MessageBox from '@/components/settings/MessageBox.vue'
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
import { formatTime } from '@/lib/dates'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { computed, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import PreviewList from './PreviewList.vue'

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
const preview = shallowRef<Preview | null>(null)
const failure = shallowRef<Failure | null>(null)
const isApplying = ref(false)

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

/** Files that stay as they are don't count. */
const changesNothing = computed(() => !!preview.value && preview.value.files.every((file) => file.kind === 'unused'))
/** For everyone, but only seen while there is nothing else to see. */
const status = computed(() => {
  if (!preview.value) return !failure.value || failure.value.code === 'import_changed' ? t('transfer.checking') : ''
  if (preview.value.errors.length) return t('transfer.errors')
  if (changesNothing.value) return t(isRestore.value ? 'transfer.sameBackup' : 'transfer.same')
  const lists = preview.value.lists.map((list) => list.added.length + list.removed.length + Number(list.reordered))
  return t('transfer.count', lists.reduce((sum, count) => sum + count, preview.value.values.length))
})
const canApply = computed(() => !!preview.value && preview.value.errors.length === 0 && !isApplying.value)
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
  failure.value = preview.value = null
  step.value = 'choose'
  isOpen.value = true
  if (isRestore.value) void check()
}

let questions = 0

/** `reason` says why it is asked again. */
async function check(reason: Failure | null = null) {
  const question = ++questions
  step.value = 'check'
  preview.value = null
  failure.value = reason
  try {
    const answer = await config.ask(() => ipc.previewImport(offer.value!.id, choice.value))
    if (question === questions) preview.value = answer
  } catch (reason) {
    if (question === questions) failure.value = toFailure(reason)
  }
}

function goBack() {
  questions++
  failure.value = null
  step.value = 'choose'
}

async function apply() {
  isApplying.value = true
  const problem = await config.applyImport(preview.value!.id, kind.value)
  isApplying.value = false
  if (!problem) isOpen.value = false
  else if (problem.code === 'import_changed') void check(problem)
  else failure.value = problem
}

function setDisplays(on: boolean) {
  displays.value = on
  if (step.value === 'check') void check()
}

/** Nothing may be closed or changed while the files are written. */
function setOpen(next: boolean) {
  if (!isApplying.value) isOpen.value = next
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
            :disabled="isApplying"
            @change="setDisplays(($event.target as HTMLInputElement).checked)"
          >
          {{ t('transfer.displays') }}
        </label>

        <template v-if="step === 'check'">
          <MessageBox v-if="failure" :message="failure" />
          <p role="status" class="text-muted-foreground empty:hidden">{{ status }}</p>
          <template v-if="preview">
            <div v-if="preview.errors.length" class="border-destructive rounded-md border px-2.5 py-1.5">
              <ul>
                <li v-for="(error, index) in preview.errors" :key="index" class="wrap-anywhere">
                  {{ error.message }}
                  <code class="text-muted-foreground text-xs">
                    {{ [error.file, error.line].filter((part) => part !== null).join(':') }}
                  </code>
                </li>
              </ul>
            </div>
            <p v-if="preview.no_keybinds" class="border-warning rounded-md border px-2.5 py-1.5 font-semibold">
              {{ t('transfer.noKeybinds') }}
            </p>
            <p v-if="preview.needs_trial" class="border-warning rounded-md border px-2.5 py-1.5">
              {{ t('transfer.countdown') }}
            </p>
            <PreviewList :key="preview.id" :preview="preview" />
          </template>
        </template>
      </div>

      <DialogFooter>
        <DialogClose as-child><Button variant="outline" :disabled="isApplying">{{ t('app.close') }}</Button></DialogClose>
        <Button v-if="step === 'choose'" :disabled="!canContinue" @click="check()">{{ t('transfer.continue') }}</Button>
        <template v-else>
          <Button v-if="!isRestore" variant="outline" :disabled="isApplying" @click="goBack">{{ t('transfer.back') }}</Button>
          <Button v-if="!changesNothing" :disabled="!canApply" @click="apply">{{ t(`transfer.verb.${verb}`) }}</Button>
        </template>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
