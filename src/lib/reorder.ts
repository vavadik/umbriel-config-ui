import { useEventListener } from '@vueuse/core'
import { ref, watch } from 'vue'
import { isSame } from './json'

/**
 * Dragging rows to another place. The browser's own drag and drop is unreliable in embedded web
 * views, so this follows the pointer. Needs a handle with `touch-action: none`.
 *
 * `items` is what the rows show. If that changes, a drag ends without moving anything.
 */
export function useReorder(rows: () => HTMLElement[], items: () => unknown, move: (from: number, to: number) => void) {
  /** Where the dragged row was, and where it would go. */
  const drag = ref<{ from: number; to: number } | null>(null)
  let middles: number[] = []

  watch(items, (now, before) => {
    if (!isSame(now, before)) drag.value = null
  })

  useEventListener(window, 'keydown', (event) => {
    if (event.key !== 'Escape' || !drag.value) return
    event.stopPropagation()
    drag.value = null
  }, { capture: true })

  function start(event: PointerEvent, from: number) {
    if (event.button !== 0) return
    const handle = event.currentTarget as HTMLElement
    handle.setPointerCapture(event.pointerId)
    middles = rows().map((row) => {
      const { top, height } = row.getBoundingClientRect()
      return top + height / 2
    })
    drag.value = { from, to: from }
  }

  function follow(event: PointerEvent) {
    if (!drag.value) return
    const { from } = drag.value
    drag.value = { from, to: middles.filter((middle, index) => index !== from && middle < event.clientY).length }
  }

  function drop() {
    const place = drag.value
    drag.value = null
    if (place && place.from !== place.to) move(place.from, place.to)
  }

  /** Marks the edge where the dragged row would land. */
  function edgeOf(index: number): 'above' | 'below' | null {
    if (!drag.value || drag.value.to !== index || drag.value.from === index) return null
    return drag.value.from < index ? 'below' : 'above'
  }

  return {
    drag,
    edgeOf,
    handle: (index: number) => ({
      onPointerdown: (event: PointerEvent) => start(event, index),
      onPointermove: follow,
      onPointerup: drop,
      onPointercancel: () => (drag.value = null),
    }),
  }
}

/** The list with one item somewhere else. */
export function moved<T>(items: T[], from: number, to: number): T[] {
  const result = [...items]
  result.splice(to, 0, ...result.splice(from, 1))
  return result
}
