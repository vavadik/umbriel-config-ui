<script setup lang="ts">
import MessageBox from '@/components/settings/MessageBox.vue'
import type { Changes } from '@/lib/changes'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import PreviewList from './PreviewList.vue'

/** `same` is what to say when nothing changes. */
const props = defineProps<{ changes: Changes; same: string }>()
const { t } = useI18n()
const preview = computed(() => props.changes.preview)

/** For everyone, but only seen while there is nothing else to see. */
const status = computed(() => {
  const { failure, isNothing } = props.changes
  if (!preview.value) return !failure || failure.code === 'import_changed' ? t('transfer.checking') : ''
  if (preview.value.errors.length) return t('transfer.errors')
  if (isNothing) return props.same
  const lists = preview.value.lists.map((list) => list.added.length + list.removed.length + Number(list.reordered))
  return t('transfer.count', lists.reduce((sum, count) => sum + count, preview.value.values.length))
})
</script>

<template>
  <MessageBox v-if="changes.failure" :message="changes.failure" />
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
