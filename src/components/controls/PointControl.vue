<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { useDraft } from '@/lib/draft'
import { numberProblem, readNumber } from '@/lib/numbers'
import type { Setting } from '@/lib/sections'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const part = (index: number) => () => (props.value as number[] | null)?.[index]?.toString() ?? ''
const { text: x, typed: typedX, discard: discardX } = useDraft(part(0))
const { text: y, typed: typedY, discard: discardY } = useDraft(part(1))
const error = ref<string | null>(null)

/** Both numbers belong together, so nothing is saved between them. */
function leave(event: FocusEvent) {
  if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) commit()
}

function commit() {
  if (typedX() === null && typedY() === null) return cancel()
  if (x.value.trim() === '' && y.value.trim() === '') {
    cancel()
    return emit('change', null)
  }
  const point = [readNumber(x.value), readNumber(y.value)]
  const problem = point.map((number) => numberProblem(number, props.setting.option)).find(Boolean)
  error.value = problem ? t(`setting.invalid.${problem.key}`, problem.params) : null
  if (error.value) return
  cancel()
  emit('change', point)
}

function cancel() {
  discardX()
  discardY()
  error.value = null
}
</script>

<template>
  <div class="flex flex-col items-end gap-1">
    <div
      role="group"
      :aria-label="setting.description.label"
      class="flex items-center gap-2"
      @focusout="leave"
      @keydown.enter="commit"
      @keydown.esc="cancel"
    >
      <label class="flex items-center gap-1.5">
        {{ t('control.point.x') }}
        <Input
          v-model="x"
          :disabled="disabled"
          :aria-label="t('control.point.labelX', { setting: setting.description.label })"
          inputmode="numeric"
          class="w-20 disabled:cursor-default disabled:opacity-100"
        />
      </label>
      <label class="flex items-center gap-1.5">
        {{ t('control.point.y') }}
        <Input
          v-model="y"
          :disabled="disabled"
          :aria-label="t('control.point.labelY', { setting: setting.description.label })"
          inputmode="numeric"
          class="w-20 disabled:cursor-default disabled:opacity-100"
        />
      </label>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
  </div>
</template>
