<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { useDraft } from '@/lib/draft'
import type { Setting } from '@/lib/sections'
import { useSliding } from '@/lib/sliding'
import {
  ColorAreaArea,
  ColorAreaRoot,
  ColorAreaThumb,
  ColorSliderRoot,
  ColorSliderThumb,
  ColorSliderTrack,
} from 'reka-ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const value = computed(() => props.value as string | null)
const { moving, move, release, startDragging, startKeys, cancel, follow } = useSliding(change)
const shown = computed(() => moving.value ?? value.value)
const { text, typed, discard } = useDraft(() => shown.value ?? '')
const error = ref(false)
watch(value, follow)

/** The parts always give a hex color, although their type allows more. */
function pick(color: unknown) {
  move(color as string)
  cancelTyping()
}

function change(color: string | null) {
  if (color?.toLowerCase() !== value.value?.toLowerCase()) emit('change', color)
}

function commit() {
  const color = typed()?.trim()
  if (color === undefined) return cancelTyping()
  const isEmpty = color === '' && props.setting.option.default === null
  error.value = !isEmpty && !/^#([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/i.test(color)
  if (error.value) return
  cancel()
  cancelTyping()
  change(isEmpty ? null : color.length === 4 ? color.replace(/[\da-f]/gi, '$&$&') : color)
}

function cancelTyping() {
  discard()
  error.value = false
}
</script>

<template>
  <div class="flex flex-col items-end gap-1">
    <div class="flex items-center gap-2.5">
      <Popover>
        <PopoverTrigger
          :disabled="disabled"
          :aria-label="t('setting.color.open', { setting: setting.description.label })"
          class="checkerboard focus-visible:ring-ring/50 size-7 overflow-hidden rounded-md border outline-none focus-visible:ring-3 disabled:cursor-default"
        >
          <span class="block size-full" :style="{ backgroundColor: shown ?? '' }" />
        </PopoverTrigger>
        <PopoverContent align="end" class="w-64 gap-3">
          <!-- Before the parts below handle the event themselves. -->
          <div class="flex flex-col gap-3" @pointerdown.capture="startDragging" @keydown.capture="startKeys">
            <ColorAreaRoot
              v-slot="{ style }"
              :model-value="shown ?? '#000000'"
              color-space="hsb"
              x-channel="saturation"
              y-channel="brightness"
              @update:model-value="pick"
              @change-end="release"
            >
              <ColorAreaArea class="relative h-40 w-full cursor-pointer touch-none rounded-md" :style="style">
                <ColorAreaThumb
                  :aria-label="t('setting.color.area')"
                  class="focus-visible:ring-ring size-4 rounded-full border-2 border-white shadow outline-none focus-visible:ring-3"
                />
              </ColorAreaArea>
            </ColorAreaRoot>
            <ColorSliderRoot
              v-for="channel in ['hue', 'alpha'] as const"
              :key="channel"
              :channel="channel"
              :model-value="shown ?? '#000000'"
              class="relative flex h-4 w-full cursor-pointer touch-none items-center"
              @update:model-value="pick"
              @change-end="release"
            >
              <ColorSliderTrack class="h-3 w-full rounded-full" :class="{ checkerboard: channel === 'alpha' }" />
              <ColorSliderThumb
                :aria-label="t(`setting.color.${channel}`)"
                class="focus-visible:ring-ring block size-4 rounded-full border-2 border-white shadow outline-none focus-visible:ring-3"
              />
            </ColorSliderRoot>
          </div>
        </PopoverContent>
      </Popover>
      <Input
        v-model="text"
        :disabled="disabled"
        :aria-label="setting.description.label"
        :aria-invalid="error || undefined"
        class="w-28 disabled:cursor-default disabled:opacity-100"
        @keydown.enter="commit"
        @keydown.esc="cancelTyping"
        @blur="commit"
      />
    </div>
    <p v-if="error" role="alert">{{ t('setting.invalid.color') }}</p>
  </div>
</template>
