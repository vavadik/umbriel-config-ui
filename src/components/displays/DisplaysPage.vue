<script setup lang="ts">
import { Button } from '@/components/ui/button'
import type { Problem } from '@/lib/arrange'
import { ipc, toFailure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { useDisplaysStore } from '@/stores/displays'
import { TriangleAlert } from '@lucide/vue'
import { useTimeoutFn } from '@vueuse/core'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ApplyBar from './ApplyBar.vue'
import DisplayCanvas from './DisplayCanvas.vue'
import DisplayGroups from './DisplayGroups.vue'

defineProps<{ onlyChanged: boolean }>()
const { t } = useI18n()
const config = useConfigStore()
const store = useDisplaysStore()

const canSave = computed(() => !!config.state?.can_save)
const off = computed(() => store.displays.filter((display) => !store.isOn(display)))
const canPlace = computed(
  () => canSave.value && store.displays.some((display) => store.isOn(display) && (!store.isAutomatic(display) || store.isMoved(display))),
)

/** While the names are shown. */
const isIdentifying = ref(false)
const { start } = useTimeoutFn(() => (isIdentifying.value = false), 3000, { immediate: false })

async function identify() {
  isIdentifying.value = true
  try {
    await ipc.identifyDisplays()
  } catch (reason) {
    config.notice = { kind: 'failed', failure: toFailure(reason) }
  }
  start()
}

const isShared = (name: string) => store.displays.some((display) => display.name === name && store.isShared(display))
const labelOf = (name: string) => store.displays.find((display) => display.name === name)?.label ?? name

function explain(problem: Problem): string {
  const name = labelOf(problem.id)
  return problem.kind === 'gap' ? t('displays.gap', { name }) : t('displays.overlap', { name, other: labelOf(problem.other) })
}
</script>

<template>
  <div class="mb-2 flex flex-wrap items-center gap-2">
    <p class="text-muted-foreground min-w-0 flex-1">{{ store.boxes.length > 1 ? t('displays.hint') : '' }}</p>
    <Button size="sm" variant="outline" :disabled="isIdentifying" @click="identify">{{ t('displays.identify') }}</Button>
    <Button size="sm" variant="outline" :disabled="!canPlace" @click="store.placeAutomatically()">
      {{ t('displays.automatic') }}
    </Button>
  </div>
  <DisplayCanvas />
  <div role="status">
    <div v-for="problem in store.problems" :key="JSON.stringify(problem)" class="mt-2 flex items-center gap-2">
      <TriangleAlert class="text-warning size-4 shrink-0" aria-hidden="true" />
      <span class="wrap-anywhere">{{ explain(problem) }}</span>
      <Button v-if="canSave && !isShared(problem.id)" size="xs" variant="outline" @click="store.reattach(problem.id)">{{ t('displays.fix') }}</Button>
    </div>
  </div>
  <div v-if="off.length" data-off class="mt-2.5 flex flex-wrap items-center gap-2">
    <span class="text-muted-foreground">{{ t('displays.off') }}</span>
    <div
      v-for="display in off"
      :key="display.name"
      class="bg-card flex items-center gap-2 rounded-lg border border-dashed py-1 pr-1.5 pl-1.5"
      :class="{ 'border-primary': store.selected?.name === display.name }"
    >
      <Button size="sm" variant="ghost" :aria-pressed="store.selected?.name === display.name" @click="store.select(display.name)">
        {{ display.label }}
        <span v-if="display.label !== display.name" class="text-muted-foreground">{{ display.name }}</span>
      </Button>
      <Button
        size="sm"
        variant="outline"
        :disabled="!canSave"
        :aria-label="t('displays.turnOnName', { name: display.label })"
        @click="store.set(display.name, 'enabled', true)"
      >
        {{ t('displays.turnOn') }}
      </Button>
    </div>
  </div>
  <DisplayGroups v-if="store.selected" :display="store.selected" :only-changed="onlyChanged" />
  <slot />
  <ApplyBar v-if="canSave" />
</template>
