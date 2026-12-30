<script setup lang="ts">
import { problems as problemsOf, snap, type Box } from '@/lib/arrange'
import { useConfigStore } from '@/stores/config'
import { useDisplaysStore } from '@/stores/displays'
import { useElementSize } from '@vueuse/core'
import { computed, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'

/** How close, in pixels of the screen, an edge has to be to snap. */
const REACH = 12
/** Room around the displays, so one can be dragged to either side. */
const MARGIN = 48
const HEIGHT = 330

const { t } = useI18n()
const config = useConfigStore()
const store = useDisplaysStore()

const canvas = useTemplateRef<HTMLElement>('canvas')
const { width } = useElementSize(canvas)

/** One display alone has nothing to be placed next to. */
function canMove({ id }: Box): boolean {
  const display = store.displays.find((display) => display.name === id)
  return !!config.state?.can_save && store.boxes.length > 1 && !!display && !store.isShared(display)
}

/** Where the display is while it is dragged. The store hears about it at the end. */
const dragged = shallowRef<Box | null>(null)
const boxes = computed(() => store.boxes.map((box) => (box.id === dragged.value?.id ? dragged.value : box)))
const bad = computed(() => new Set(problemsOf(boxes.value).map(({ id }) => id)))

/** Follows only the store, so the picture keeps its scale during a drag. */
const view = computed(() => {
  const [first] = store.boxes
  if (!first) return { scale: 1, left: 0, top: 0 }
  const left = Math.min(...store.boxes.map((box) => box.x))
  const top = Math.min(...store.boxes.map((box) => box.y))
  const across = Math.max(...store.boxes.map((box) => box.x + box.width)) - left
  const down = Math.max(...store.boxes.map((box) => box.y + box.height)) - top
  // The width is unknown until the page is drawn.
  const room = width.value || 800
  const scale = Math.min((room - 2 * MARGIN) / across, (HEIGHT - 2 * MARGIN) / down)
  return { scale, left: (room - across * scale) / 2 - left * scale, top: (HEIGHT - down * scale) / 2 - top * scale }
})

function styleOf(box: Box) {
  const { scale, left, top } = view.value
  return {
    left: `${left + box.x * scale}px`,
    top: `${top + box.y * scale}px`,
    width: `${box.width * scale}px`,
    height: `${box.height * scale}px`,
  }
}

const labelOf = (name: string) => store.displays.find((display) => display.name === name)?.label ?? name
const describe = ({ id, x, y }: Box) => t('displays.at', { name: labelOf(id), x, y })

let start: { x: number; y: number; box: Box } | null = null

function press(event: PointerEvent, box: Box) {
  if (event.button !== 0) return
  const element = event.currentTarget as HTMLElement
  element.focus()
  store.select(box.id)
  if (!canMove(box)) return
  // Keeps the movement coming when the pointer leaves the display.
  element.setPointerCapture?.(event.pointerId)
  start = { x: event.clientX, y: event.clientY, box }
}

function move(event: PointerEvent) {
  if (!start) return
  const { scale } = view.value
  const { box } = start
  const [byX, byY] = [event.clientX - start.x, event.clientY - start.y]
  // A click with an unsteady hand isn't a drag.
  if (!dragged.value && Math.hypot(byX, byY) < 3) return
  const next = { ...box, x: Math.round(box.x + byX / scale), y: Math.round(box.y + byY / scale) }
  const others = store.boxes.filter((other) => other.id !== box.id)
  dragged.value = event.altKey ? next : { ...next, ...snap(next, others, REACH / scale) }
}

function release() {
  const box = dragged.value
  stop()
  if (box) place(box)
}

function stop() {
  start = dragged.value = null
}

const announced = ref('')

function place(box: Box) {
  store.place(box.id, box.x, box.y)
  announced.value = describe(box)
}

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
}

function handleKey(event: KeyboardEvent, box: Box) {
  if (event.key === 'Escape') return stop()
  const arrow = ARROWS[event.key]
  if (!arrow || start) return
  event.preventDefault()
  store.select(box.id)
  if (!canMove(box)) return
  const step = event.shiftKey ? 100 : 10
  place({ ...box, x: box.x + arrow[0] * step, y: box.y + arrow[1] * step })
}
</script>

<template>
  <div
    ref="canvas"
    role="group"
    :aria-label="t('displays.canvas')"
    class="bg-card relative touch-none overflow-hidden rounded-lg border"
    :style="{ height: `${HEIGHT}px` }"
  >
    <button
      v-for="box in boxes"
      :key="box.id"
      type="button"
      :data-display="box.id"
      :data-width="box.width"
      :aria-label="describe(box)"
      :aria-pressed="store.selected?.name === box.id"
      :title="labelOf(box.id)"
      class="bg-secondary focus-visible:ring-ring/50 absolute flex flex-col items-center justify-center overflow-hidden rounded-md border-2 p-1 text-center outline-none select-none focus-visible:ring-3"
      :class="[
        store.selected?.name === box.id ? 'border-primary' : bad.has(box.id) ? 'border-warning' : 'border-input',
        dragged?.id === box.id ? 'z-10 cursor-grabbing opacity-90' : canMove(box) ? 'cursor-grab' : 'cursor-pointer',
      ]"
      :style="styleOf(box)"
      @pointerdown="press($event, box)"
      @pointermove="move"
      @pointerup="release"
      @pointercancel="stop"
      @click="store.select(box.id)"
      @keydown="handleKey($event, box)"
    >
      <span class="w-full truncate font-semibold">{{ labelOf(box.id) }}</span>
      <span v-if="labelOf(box.id) !== box.id" class="text-muted-foreground w-full truncate text-xs">{{ box.id }}</span>
      <span class="text-muted-foreground w-full truncate text-xs">
        {{ t('displays.size', { width: box.width, height: box.height }) }}
      </span>
    </button>
    <div data-announce role="status" class="sr-only">{{ announced }}</div>
  </div>
</template>
