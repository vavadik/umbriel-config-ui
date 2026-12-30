import { useTimeoutFn } from '@vueuse/core'
import { onBeforeUnmount, shallowRef } from 'vue'

/** How long to wait for another arrow key before saving. */
const KEY_PAUSE = 400

/** Saves once per drag, or once after a few key presses, instead of on every step. */
export function useSliding<T>(save: (value: T) => void) {
  /** The value while it moves, otherwise null. */
  const moving = shallowRef<T | null>(null)
  let isDragging = false
  const { start, stop, isPending } = useTimeoutFn(finish, KEY_PAUSE, { immediate: false })

  onBeforeUnmount(() => {
    if (isPending.value) finish()
  })

  function finish() {
    stop()
    const value = moving.value
    moving.value = null
    if (value !== null) save(value as T)
  }

  return {
    moving,
    move: (value: T) => (moving.value = value),
    /** Saves now what is waiting. */
    finish,
    /** With keys, this comes just before the last `move`. */
    release: () => (isDragging ? finish() : start()),
    startDragging: () => (isDragging = true),
    startKeys: () => (isDragging = false),
    cancel() {
      stop()
      moving.value = null
    },
    /** The setting changed; that ends a drag that came back to where it started. */
    follow() {
      if (!isPending.value) moving.value = null
    },
  }
}
