<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { numberProblem, readNumber } from '@/lib/numbers'
import { isPattern } from '@/lib/matching'
import { moved, useReorder } from '@/lib/reorder'
import type { Setting } from '@/lib/sections'
import { formatToml } from '@/lib/toml'
import { ArrowDown, ArrowUp, GripVertical, Plus, X } from '@lucide/vue'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ListItem from './ListItem.vue'

type Entry = string | number

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const label = computed(() => props.setting.description.label)
const type = computed(() => props.setting.option.type)
const isNumeric = computed(() => type.value.startsWith('float') || type.value.startsWith('int'))
const entries = computed(() => {
  const { value } = props
  return value === null || value === undefined ? [] : ((Array.isArray(value) ? value : [value]) as Entry[])
})
const isAdding = ref(false)

const list = useTemplateRef<HTMLElement>('list')
const addButton = useTemplateRef<InstanceType<typeof Button>>('addButton')
const { drag, edgeOf, handle } = useReorder(
  () => [...(list.value?.querySelectorAll<HTMLElement>('li[data-entry]') ?? [])],
  () => entries.value,
  (from, to) => save(moved(entries.value, from, to)),
)

const show = (entry: Entry) => (typeof entry === 'number' ? formatToml(entry) : entry)

function check(text: string): string | null {
  if (props.setting.option.format === 'regex' && !isPattern(text)) return t('rules.badPattern')
  const problem = isNumeric.value ? numberProblem(readNumber(text), props.setting.option) : null
  return problem && t(`setting.invalid.${problem.key}`, problem.params)
}

function save(next: Entry[]) {
  if (type.value === 'string_or_string_array' && next.length < 2) return emit('change', next[0] ?? null)
  emit('change', next.length === 0 && props.setting.option.default === null ? null : next)
}

const read = (text: string): Entry => (isNumeric.value ? readNumber(text) : text)

function edit(index: number, text: string) {
  if (text === '') return remove(index, false)
  save(entries.value.map((entry, other) => (other === index ? read(text) : entry)))
}

function add(text: string, enter: boolean) {
  // After Enter the field stays, empty again, for the next one.
  isAdding.value = enter && text !== ''
  if (text !== '') save([...entries.value, read(text)])
}

async function startAdding() {
  isAdding.value = true
  await focus(entries.value.length)
}

async function remove(index: number, moveFocus = true) {
  save(entries.value.filter((_, other) => other !== index))
  if (moveFocus) await focus(index)
}

/** On the entry at this place, or on Add below the last one. */
async function focus(index: number) {
  await nextTick()
  const field = list.value?.querySelectorAll<HTMLElement>('input')[index]
  ;(field ?? (addButton.value?.$el as HTMLElement | undefined))?.focus()
}
</script>

<template>
  <div role="group" :aria-label="label" class="flex w-80 flex-col items-stretch gap-1.5">
    <p v-if="disabled && !entries.length" class="text-muted-foreground">{{ t('setting.emptyList') }}</p>
    <ul v-if="entries.length || isAdding" ref="list" class="flex flex-col gap-1.5">
      <li
        v-for="(entry, index) in entries"
        :key="index"
        data-entry
        class="relative flex items-start gap-0.5"
        :class="[
          { 'opacity-50': drag?.from === index },
          edgeOf(index) && 'before:bg-primary before:absolute before:inset-x-0 before:h-0.5',
          edgeOf(index) === 'above' ? 'before:-top-1' : 'before:-bottom-1',
        ]"
      >
        <button
          v-if="!disabled && entries.length > 1"
          type="button"
          tabindex="-1"
          :aria-label="t('control.list.drag', { number: index + 1 })"
          class="text-muted-foreground flex h-8 w-5 shrink-0 cursor-grab touch-none items-center"
          v-bind="handle(index)"
        >
          <GripVertical aria-hidden="true" class="size-4" />
        </button>
        <ListItem
          :text="show(entry)"
          :label="t('control.list.entry', { setting: label, number: index + 1 })"
          :disabled="disabled"
          :numeric="isNumeric"
          :check="check"
          @commit="(text) => edit(index, text)"
        />
        <template v-if="!disabled">
          <template v-if="entries.length > 1">
            <Button
              size="icon-sm"
              variant="ghost"
              class="mt-0.5"
              :disabled="index === 0"
              :aria-label="t('control.list.up', { number: index + 1 })"
              @click="save(moved(entries, index, index - 1))"
            >
              <ArrowUp aria-hidden="true" />
            </Button>
            <Button
              size="icon-sm"
              variant="ghost"
              class="mt-0.5"
              :disabled="index === entries.length - 1"
              :aria-label="t('control.list.down', { number: index + 1 })"
              @click="save(moved(entries, index, index + 1))"
            >
              <ArrowDown aria-hidden="true" />
            </Button>
          </template>
          <Button
            size="icon-sm"
            variant="ghost"
            class="mt-0.5"
            :aria-label="t('control.list.remove', { number: index + 1 })"
            @click="remove(index)"
          >
            <X aria-hidden="true" />
          </Button>
        </template>
      </li>
      <li v-if="isAdding">
        <ListItem
          text=""
          is-new
          :label="t('control.list.new', { setting: label })"
          :numeric="isNumeric"
          :check="check"
          @commit="add"
          @cancel="isAdding = false"
        />
      </li>
    </ul>
    <Button v-if="!disabled" ref="addButton" size="sm" variant="outline" class="self-end" @click="startAdding">
      <Plus aria-hidden="true" />{{ t('control.list.add') }}
    </Button>
  </div>
</template>
