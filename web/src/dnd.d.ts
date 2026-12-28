// Events sent by svelte-dnd-action.
import type { DndEvent } from 'svelte-dnd-action'

declare module 'svelte/elements' {
  interface HTMLAttributes<T> {
    onconsider?: (event: CustomEvent<DndEvent<any>>) => void
    onfinalize?: (event: CustomEvent<DndEvent<any>>) => void
  }
}
