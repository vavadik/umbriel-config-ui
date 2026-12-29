import type { ActionInfo } from '@/bindings/ActionInfo'
import { ipc } from '@/lib/ipc'
import { defineStore } from 'pinia'
import { shallowRef } from 'vue'

/** What keybinds and hot corners can do. Read once, because it only changes with Umbriel itself. */
export const useActionsStore = defineStore('actions', () => {
  const actions = shallowRef<ActionInfo[]>([])
  let reading: Promise<void> | null = null

  function load(): Promise<void> {
    reading ??= ipc.listActions().then(
      (list) => void (actions.value = list),
      // Without the list, actions are just typed. The next control tries again.
      () => void (reading = null),
    )
    return reading
  }

  const find = (name: string) => actions.value.find((action) => action.name === name)

  return { actions, load, find }
})

/** Whether an action can do without arguments. Everything in square brackets is optional. */
export function needsArguments({ arguments: form }: ActionInfo): boolean {
  let depth = 0
  for (const letter of form) {
    if (letter === '[') depth++
    else if (letter === ']') depth--
    else if (depth === 0 && letter !== ' ') return true
  }
  return false
}
