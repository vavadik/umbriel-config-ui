<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { useDraft } from '@/lib/draft'
import type { Setting } from '@/lib/sections'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const { text, typed, discard } = useDraft(() => (props.value as string | null) ?? '')
const error = ref(false)

function commit() {
  const color = typed()?.trim() ?? null
  if (color === null) return cancel()
  const isEmpty = color === '' && props.setting.option.default === null
  error.value = !isEmpty && !/^#([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/i.test(color)
  if (error.value) return
  cancel()
  emit('change', isEmpty ? null : color.length === 4 ? color.replace(/[\da-f]/gi, '$&$&') : color)
}

function cancel() {
  discard()
  error.value = false
}
</script>

<template>
  <div class="flex flex-col items-end gap-1">
    <div class="flex items-center gap-2.5">
      <span aria-hidden="true" class="size-7 rounded-md border" :style="{ backgroundColor: (value as string) ?? '' }" />
      <Input
        v-model="text"
        :disabled="disabled"
        :aria-label="setting.description.label"
        :aria-invalid="error || undefined"
        class="w-28 disabled:cursor-default disabled:opacity-100"
        @keydown.enter="commit"
        @keydown.esc="cancel"
        @blur="commit"
      />
    </div>
    <p v-if="error" role="alert">{{ t('setting.invalid.color') }}</p>
  </div>
</template>
