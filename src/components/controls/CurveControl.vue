<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { EASE } from '@/lib/entries'
import { isSame } from '@/lib/json'
import type { Setting } from '@/lib/sections'
import { useSliding } from '@/lib/sliding'
import { withoutNoise } from '@/lib/toml'
import { useEventListener, usePreferredReducedMotion } from '@vueuse/core'
import { computed, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import NumberControl from './NumberControl.vue'

type Curve = [x1: number, y1: number, x2: number, y2: number]

/** The size of the graph, and how much it shows above and below the ends of the curve. */
const WIDTH = 100
const HEIGHT = 150
const MARGIN = 0.25
/** How far a point can be dragged up and down. Any number can be typed. */
const LOWEST = -1
const HIGHEST = 2
const STEP = 0.01
const DURATION = 900
const READY_MADE: Record<string, Curve> = {
  linear: [0, 0, 1, 1],
  ease: EASE as Curve,
  easeIn: [0.42, 0, 1, 1],
  easeOut: [0, 0, 0.58, 1],
  easeInOut: [0.42, 0, 0.58, 1],
  overshoot: [0.34, 1.56, 0.64, 1],
}
const POINTS = [
  { name: 'first', at: 0 },
  { name: 'second', at: 2 },
] as const
const KEYS: Record<string, [x: number, y: number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, 1],
  ArrowDown: [0, -1],
}

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const { moving, move, release, startDragging, startKeys, cancel, finish, follow } = useSliding<Curve>(change)
const saved = computed(() => ((props.value as number[] | null) ?? EASE).map(withoutNoise) as Curve)
const curve = computed(() => moving.value ?? saved.value)
watch(saved, (now, before) => isSame(now, before) || follow())

function change(next: Curve) {
  if (!isSame(next, props.value)) emit('change', next)
}

/** The heights the graph shows. It stays the same during a drag, so the point stays under the pointer. */
const rangeOf = ([, y1, , y2]: Curve) => ({ low: Math.min(-MARGIN, y1, y2), high: Math.max(1 + MARGIN, y1, y2) })
const held = ref<{ index: number; range: ReturnType<typeof rangeOf> } | null>(null)
const range = computed(() => held.value?.range ?? rangeOf(curve.value))

const toX = (x: number) => withoutNoise(x * WIDTH)
const toY = (y: number) => withoutNoise(((range.value.high - y) / (range.value.high - range.value.low)) * HEIGHT)
const path = computed(() => {
  const [x1, y1, x2, y2] = curve.value
  return `M0 ${toY(0)} C${toX(x1)} ${toY(y1)} ${toX(x2)} ${toY(y2)} ${WIDTH} ${toY(1)}`
})

const round = (value: number, low: number, high: number) =>
  withoutNoise(Math.round(Math.min(high, Math.max(low, value)) / STEP) * STEP)

function put(index: number, x: number, y: number, low = LOWEST, high = HIGHEST) {
  const next: Curve = [...curve.value]
  next[index] = round(x, 0, 1)
  next[index + 1] = round(y, low, high)
  move(next)
}

const plot = useTemplateRef<SVGElement>('plot')

function start(event: PointerEvent, index: number) {
  if (props.disabled || event.button !== 0) return
  const handle = event.currentTarget as SVGElement
  handle.setPointerCapture(event.pointerId)
  handle.focus()
  startDragging()
  held.value = { index, range: rangeOf(curve.value) }
}

function drag(event: PointerEvent) {
  if (!held.value) return
  const { left, top, width, height } = plot.value!.getBoundingClientRect()
  const { index, range } = held.value
  put(index, (event.clientX - left) / width, range.high - ((event.clientY - top) / height) * (range.high - range.low))
}

function drop() {
  if (!held.value) return
  held.value = null
  release()
}

function leaveAsItWas() {
  held.value = null
  cancel()
}

useEventListener(window, 'keydown', (event) => {
  if (event.key !== 'Escape' || !held.value) return
  event.stopPropagation()
  leaveAsItWas()
}, { capture: true })

function press(event: KeyboardEvent, index: number) {
  const direction = KEYS[event.key]
  if (props.disabled || !direction || held.value) return
  event.preventDefault()
  startKeys()
  const step = event.shiftKey ? STEP * 10 : STEP
  const [x, y] = [curve.value[index]!, curve.value[index + 1]!]
  // A typed height can be further out, and a key shouldn't make it jump back.
  put(index, x + direction[0] * step, y + direction[1] * step, Math.min(LOWEST, y), Math.max(HIGHEST, y))
  release()
}

const fields = computed(() =>
  POINTS.flatMap(({ name, at }) =>
    (['x', 'y'] as const).map((axis, offset) => {
      const limits = axis === 'x' ? { min: 0, max: 1 } : { min: null, max: null }
      const label = t('control.curve.field', { point: t(`control.curve.${name}`), axis: t(`control.point.${axis}`) })
      const setting: Setting = {
        ...props.setting,
        option: { ...props.setting.option, type: 'float', format: null, default: 0, ...limits },
        description: { label, description: null, unit: null, restart: false },
      }
      return { index: at + offset, setting }
    }),
  ),
)

function type(index: number, value: unknown) {
  const next: Curve = [...curve.value]
  next[index] = value as number
  leaveAsItWas()
  change(next)
}

const current = computed(() => Object.keys(READY_MADE).find((name) => isSame(READY_MADE[name], curve.value)))

function choose(name: unknown) {
  leaveAsItWas()
  change([...READY_MADE[name as string]!])
}

const motion = usePreferredReducedMotion()
const dot = useTemplateRef<HTMLElement>('dot')

function play() {
  const frames = [{ left: '0%' }, { left: '100%' }]
  dot.value?.animate(frames, { duration: DURATION, easing: `cubic-bezier(${curve.value.join(', ')})`, fill: 'none' })
}
</script>

<template>
  <div role="group" :aria-label="setting.description.label" class="flex items-center gap-5 max-[760px]:flex-wrap">
    <div class="flex w-40 flex-col gap-3">
      <div class="bg-muted/40 rounded-md border px-3 py-1">
        <svg ref="plot" data-plot :viewBox="`0 0 ${WIDTH} ${HEIGHT}`" class="block w-full overflow-visible">
          <g class="stroke-border" stroke-width="0.7">
            <line x1="0" :x2="WIDTH" :y1="toY(0)" :y2="toY(0)" />
            <line x1="0" :x2="WIDTH" :y1="toY(1)" :y2="toY(1)" />
          </g>
          <g class="stroke-muted-foreground" stroke-width="1">
            <line x1="0" :y1="toY(0)" :x2="toX(curve[0])" :y2="toY(curve[1])" />
            <line :x1="WIDTH" :y1="toY(1)" :x2="toX(curve[2])" :y2="toY(curve[3])" />
          </g>
          <path :d="path" class="stroke-primary" fill="none" stroke-width="2" stroke-linecap="round" />
          <circle
            v-for="{ name, at } in POINTS"
            :key="name"
            role="slider"
            :tabindex="disabled ? undefined : 0"
            :aria-label="t(`control.curve.${name}`)"
            :aria-disabled="disabled || undefined"
            aria-valuemin="0"
            aria-valuemax="1"
            :aria-valuenow="curve[at]"
            :aria-valuetext="t('control.curve.at', { x: curve[at], y: curve[at + 1] })"
            :cx="toX(curve[at]!)"
            :cy="toY(curve[at + 1]!)"
            r="5"
            stroke-width="1.5"
            class="fill-background stroke-primary focus-visible:fill-primary touch-none outline-none"
            :class="disabled ? '' : 'cursor-pointer'"
            @pointerdown="start($event, at)"
            @pointermove="drag"
            @pointerup="drop"
            @pointercancel="leaveAsItWas"
            @keydown="press($event, at)"
            @blur="held || finish()"
          />
        </svg>
      </div>
      <div v-if="motion !== 'reduce'" class="flex items-center gap-3">
        <Button size="xs" variant="outline" @click="play">{{ t('control.curve.play') }}</Button>
        <!-- Room at both ends, because a curve can go past them. -->
        <div aria-hidden="true" class="flex-1 overflow-hidden px-4 py-1">
          <div class="bg-border relative h-0.5">
            <span ref="dot" class="bg-primary absolute -top-1 left-0 -ml-1.25 size-2.5 rounded-full" />
          </div>
        </div>
      </div>
    </div>
    <div class="flex flex-col items-start gap-2">
      <Select v-if="!disabled" :model-value="current ?? ''" @update:model-value="choose">
        <SelectTrigger :aria-label="t('control.curve.start')" class="w-full">
          <SelectValue :placeholder="t('control.curve.start')">
            {{ current ? t(`control.curve.readyMade.${current}`) : t('control.curve.start') }}
          </SelectValue>
        </SelectTrigger>
        <SelectContent>
          <SelectItem v-for="(_, name) in READY_MADE" :key="name" :value="name">
            {{ t(`control.curve.readyMade.${name}`) }}
          </SelectItem>
        </SelectContent>
      </Select>
      <label v-for="field in fields" :key="field.index" class="flex w-full items-center justify-between gap-3">
        <span class="text-muted-foreground">{{ field.setting.description.label }}</span>
        <NumberControl
          plain
          :setting="field.setting"
          :value="curve[field.index]"
          :disabled="disabled"
          @change="(value: unknown) => type(field.index, value)"
        />
      </label>
    </div>
  </div>
</template>
