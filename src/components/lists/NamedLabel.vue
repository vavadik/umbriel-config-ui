<script setup lang="ts">
import type { NameChange } from '@/bindings/NameChange'
import MessageBox from '@/components/settings/MessageBox.vue'
import { Input } from '@/components/ui/input'
import type { Failure } from '@/lib/ipc'
import { canChangeName, referredKind } from '@/lib/names'
import { usesOf } from '@/lib/uses'
import { useConfigStore } from '@/stores/config'
import { computed, nextTick, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import EntryMenu, { type MenuItem } from './EntryMenu.vue'

/** A name the user chose, with a menu to change it. The slot shows it. */
const props = defineProps<{ path: string[]; schemaPath: string }>()
const { t } = useI18n()
const config = useConfigStore()

const name = computed(() => props.path.at(-1)!)
/** Null while it isn't being renamed. */
const text = ref<string | null>(null)
const failure = shallowRef<Failure | null>(null)
const isBusy = computed(() => config.isNameBusy(props.path))
const input = useTemplateRef<{ $el: HTMLInputElement }>('input')

const items = computed<MenuItem[]>(() => {
  if (!config.state || !canChangeName(props.path, config.state)) return []
  return [
    { label: t('names.rename'), disabled: isBusy.value, run: () => ifUnused(startRename) },
    { label: t('list.delete'), disabled: isBusy.value, run: () => ifUnused(() => save({ kind: 'remove', path: props.path })) },
  ]
})

/** Umbriel refuses a config that names a missing curve or effect. */
function ifUnused(run: () => unknown) {
  failure.value = null
  const kind = referredKind(props.schemaPath)
  const uses = kind ? usesOf(kind, name.value, config.sections) : []
  if (uses.length) config.uses = { name: name.value, uses }
  else run()
}

async function startRename() {
  text.value = name.value
  // The menu gives the focus back to its button first.
  await nextTick()
  setTimeout(() => {
    input.value?.$el.focus()
    input.value?.$el.select()
  })
}

function stop() {
  text.value = failure.value = null
}

async function rename() {
  const to = text.value?.trim()
  if (to === undefined || isBusy.value) return
  if (to === name.value) return stop()
  await save({ kind: 'rename', path: props.path, to })
}

async function save(change: NameChange) {
  failure.value = await config.saveName(change)
  if (!failure.value) text.value = null
}
</script>

<template>
  <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
    <Input
      v-if="text !== null"
      ref="input"
      v-model="text"
      :aria-label="t('names.new')"
      :disabled="isBusy"
      spellcheck="false"
      class="my-1 h-7 w-64"
      @keydown.enter.prevent="rename"
      @keydown.esc.prevent="stop"
    />
    <slot v-else />
    <EntryMenu v-if="items.length" :label="t('list.menu', { title: name })" :items="items" />
    <MessageBox v-if="failure" :message="failure" class="mb-2 basis-full" />
  </div>
</template>
