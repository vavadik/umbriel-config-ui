<script setup lang="ts">
import type { Mention } from '@/bindings/Mention'
import { Button } from '@/components/ui/button'
import { useConfigStore } from '@/stores/config'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import SecretText from './SecretText.vue'

/** Commands or variables, for ticking. `leftOut` has the places in the offer. */
const props = defineProps<{ kind: Mention['kind']; mentions: Mention[]; leftOut: Set<number> }>()
const emit = defineEmits<{ change: [index: number, isLeftOut: boolean] }>()

const { t } = useI18n()
const config = useConfigStore()

const rows = computed(() =>
  props.mentions
    .map((mention, index) => ({ mention, index, name: config.placeOf(mention.path).label }))
    .filter(({ mention }) => mention.kind === props.kind),
)
const areAllOut = computed(() => rows.value.every(({ index }) => props.leftOut.has(index)))

function toggleAll() {
  const isLeftOut = !areAllOut.value
  rows.value.forEach(({ index }) => emit('change', index, isLeftOut))
}

/** Short, because the heading already says that these are variables. */
const nameOf = ({ mention, name }: (typeof rows.value)[number]) =>
  mention.kind === 'environment' ? mention.path.at(-1)! : name
</script>

<template>
  <section v-if="rows.length" :data-group="kind">
    <div class="mb-1 flex items-center gap-3">
      <h3 class="mr-auto font-semibold">{{ t(`transfer.${kind}`) }}</h3>
      <Button data-none size="sm" variant="ghost" @click="toggleAll">
        {{ t(areAllOut ? 'transfer.takeAll' : 'transfer.leaveOutAll') }}
      </Button>
    </div>
    <ul class="flex flex-col gap-1.5">
      <li v-for="row in rows" :key="row.index" class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <label class="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            class="accent-primary size-4 shrink-0 cursor-pointer"
            :aria-label="nameOf(row)"
            :checked="!leftOut.has(row.index)"
            @change="emit('change', row.index, !($event.target as HTMLInputElement).checked)"
          >
          <span class="wrap-anywhere">{{ nameOf(row) }}</span>
        </label>
        <SecretText v-if="kind === 'environment'" :name="nameOf(row)" :text="row.mention.text" class="ml-auto" />
        <code v-else class="text-muted-foreground ml-auto text-xs wrap-anywhere whitespace-pre-wrap">{{ row.mention.text }}</code>
      </li>
    </ul>
  </section>
</template>
