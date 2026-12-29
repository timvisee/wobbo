interface Toast {
  id: number
  text: string
  error: boolean
  /** Shows at a glance what was done. */
  icon?: 'check' | 'plus'
  action?: Action
  /** Was on screen long enough to be read out. */
  heard?: boolean
}

interface Action {
  label: string
  run: () => void
}

export const toasts = $state<Toast[]>([])
let lastToast = 0

export function toast(text: string, options: { error?: boolean; icon?: Toast['icon']; undo?: () => void; action?: Action; seconds?: number } = {}) {
  const id = ++lastToast
  const action = options.undo ? { label: 'Undo', run: options.undo } : options.action
  // Adding one task after another would pile up the same message. One with undo is about something else each time.
  const same = toasts.findIndex((toast) => toast.text === text && toast.action?.label !== 'Undo')
  if (same >= 0) toasts.splice(same, 1)
  // Keep a few at most, so they never cover the page.
  toasts.splice(0, toasts.length - 2)
  toasts.push({ id, text, error: options.error ?? false, icon: options.icon, action })
  // Not while someone is about to press the button in it.
  const leave = () => {
    const busy = matchMedia('(hover: hover)').matches ? '.toast:is(:hover, :focus-within)' : '.toast:focus-within'
    if (document.querySelector(busy)) setTimeout(leave, 1500)
    else dismiss(id)
  }
  setTimeout(leave, (options.seconds ?? (action ? 8 : 5)) * 1000)
}

/** Undo the last thing that still can be, for the keyboard. */
export function undoLast(): boolean {
  const last = toasts.findLast(({ action }) => action?.label === 'Undo')
  if (!last) return false
  last.action!.run()
  dismiss(last.id)
  announce('Undone')
  return true
}

/** For screen readers only, about what others can see happen. */
export const spoken = $state({ text: '' })
let forget: ReturnType<typeof setTimeout>
export function announce(text: string) {
  spoken.text = ''
  clearTimeout(forget)
  // Afterwards, as the same text again is not a change.
  setTimeout(() => (spoken.text = text), 30)
  forget = setTimeout(() => (spoken.text = ''), 3000)
}

export function dismiss(id: number) {
  const index = toasts.findIndex((toast) => toast.id === id)
  if (index >= 0) toasts.splice(index, 1)
}

export const showError = (error: unknown) => toast((error as Error).message, { error: true })
