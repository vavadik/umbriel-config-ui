<script setup lang="ts">
import type { ExportOffer } from '@/bindings/ExportOffer'
import type { StillThere } from '@/bindings/StillThere'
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
import { today } from '@/lib/dates'
import { ipc, toFailure, type Failure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { computed, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import CommandList from './CommandList.vue'

const { t } = useI18n()
const config = useConfigStore()

const isOpen = ref(false)
const isBusy = ref(false)
/** Stays while the dialog closes. */
const offer = shallowRef<ExportOffer>({ files: [], mentions: [] })
const outside = reactive(new Set<string>())
const leftOut = reactive(new Set<number>())
const failure = shallowRef<Failure | null>(null)
/** An export that was written, but still says something it shouldn't. */
const leak = shallowRef<{ target: string; places: StillThere[] } | null>(null)

const choices = computed(() => offer.value.files.filter((file) => file.kind === 'outside'))
const unusable = computed(() => offer.value.files.filter((file) => file.kind === 'unusable'))
const included = computed(() => offer.value.files.filter((file) => file.included))

/** Rust doesn't search for shorter ones, because they are found everywhere. */
const SHORTEST_SEARCHED = 4
const tooShort = computed(() => {
  const isShort = (line: string) => line.trim() !== '' && [...line.trim()].length < SHORTEST_SEARCHED
  const mentions = offer.value.mentions.filter((mention, index) => leftOut.has(index) && mention.text.split('\n').some(isShort))
  return mentions.map(({ path }) => (path[0] === 'environment' ? path.at(-1)! : config.placeOf(path).label))
})

async function open() {
  try {
    offer.value = await config.ask(ipc.exportOffer)
  } catch (reason) {
    config.notice = { kind: 'failed', failure: toFailure(reason) }
    return
  }
  outside.clear()
  leftOut.clear()
  failure.value = leak.value = null
  isOpen.value = true
}

const set = <T,>(all: Set<T>, one: T, isIn: boolean) => void (isIn ? all.add(one) : all.delete(one))

async function save() {
  isBusy.value = true
  failure.value = leak.value = null
  try {
    const target = await ipc.chooseExportTarget(t('transfer.exportTitle'), `umbriel-config-${today()}.tar.gz`)
    if (!target) return
    const choice = { outside: [...outside], leave_out: [...leftOut].sort((a, b) => a - b) }
    const places = await config.ask(() => ipc.exportConfig(choice, target))
    if (places.length) {
      leak.value = { target, places }
      return
    }
    isOpen.value = false
    config.notice = { kind: 'exported', target }
  } catch (reason) {
    failure.value = toFailure(reason)
  } finally {
    isBusy.value = false
  }
}

defineExpose({ open })
</script>

<template>
  <Dialog v-model:open="isOpen">
    <DialogContent :show-close-button="false" class="flex max-h-[85vh] flex-col sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>{{ t('transfer.exportTitle') }}</DialogTitle>
        <DialogDescription>{{ t('transfer.exportHelp') }}</DialogDescription>
      </DialogHeader>
      <div class="-mx-4 flex min-h-0 flex-col gap-5 overflow-y-auto px-4 pb-1">
        <section>
          <h3 class="mb-1 font-semibold">{{ t('transfer.files') }}</h3>
          <ul class="flex flex-col gap-1.5">
            <li v-for="file in included" :key="file.path"><code class="text-xs wrap-anywhere">{{ file.name }}</code></li>
            <li v-for="file in choices" :key="file.path">
              <label class="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  class="accent-primary size-4 shrink-0 cursor-pointer"
                  :aria-label="file.path"
                  :checked="outside.has(file.path)"
                  @change="set(outside, file.path, ($event.target as HTMLInputElement).checked)"
                >
                <code class="text-xs wrap-anywhere">{{ file.path }}</code>
                <span class="text-muted-foreground">{{ t('transfer.outside') }}</span>
              </label>
            </li>
          </ul>
          <div v-if="unusable.length" class="mt-2">
            <p class="text-muted-foreground">{{ t('transfer.unusable') }}</p>
            <ul>
              <li v-for="file in unusable" :key="file.path"><code class="text-xs wrap-anywhere">{{ file.path }}</code></li>
            </ul>
          </div>
        </section>
        <CommandList
          v-for="kind in ['environment', 'command'] as const"
          :key="kind"
          :kind="kind"
          :mentions="offer.mentions"
          :left-out="leftOut"
          @change="(index, isLeftOut) => set(leftOut, index, isLeftOut)"
        />
        <p class="text-muted-foreground">
          {{ t('transfer.comments') }}
          <template v-if="tooShort.length">{{ t('transfer.tooShort', { names: tooShort.join(', ') }) }}</template>
        </p>
      </div>
      <MessageBox v-if="failure" :message="failure" />
      <div v-if="leak" role="alert" class="border-warning rounded-md border px-2.5 py-1.5 wrap-anywhere">
        <p class="font-semibold">{{ t('transfer.leak', { target: leak.target }) }}</p>
        <ul>
          <li v-for="place in leak.places" :key="`${place.file} ${place.line}`">
            {{ t('transfer.leakPlace', { ...place }) }}
          </li>
        </ul>
      </div>
      <DialogFooter>
        <DialogClose as-child><Button variant="outline">{{ t('app.close') }}</Button></DialogClose>
        <Button :disabled="isBusy" @click="save">{{ t('transfer.saveAs') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
