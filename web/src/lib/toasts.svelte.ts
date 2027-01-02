interface Toast {
  id: number
  text: string
  error: boolean
  /** Shows at a glance what was done. */
  icon?: 'check' | 'plus'
  action?: Action
  /** Called when it goes away, however that happens. */
  ongone?: () => void
  /** Stays when there are many, as it has something that is nowhere else. */
  keep?: boolean
  /** Was on screen long enough to be read out. */
  heard?: boolean
}

interface Action {
  label: string
  run: () => void
}

export const toasts = $state<Toast[]>([])
let lastToast = 0

export function toast(text: string, options: { error?: boolean; icon?: Toast['icon']; undo?: () => void; action?: Action; seconds?: number; /** Doesn't stay longer than this, whatever happens. */ most?: number; ongone?: () => void } = {}) {
  const id = ++lastToast
  const action = options.undo ? { label: 'Undo', run: options.undo } : options.action
  // Adding one task after another would pile up the same message. One with undo is about something else each time.
  const same = toasts.findIndex((toast) => toast.text === text && toast.action?.label !== 'Undo')
  if (same >= 0) dismiss(toasts[same].id)
  // Keep a few at most, so they never cover the page.
  while (toasts.length > 2) dismiss((toasts.find(({ keep }) => !keep) ?? toasts[0]).id)
  toasts.push({ id, text, error: options.error ?? false, icon: options.icon, action, ongone: options.ongone, keep: (options.seconds ?? 0) > 60 })
  const until = Date.now() + (options.most ?? Infinity) * 1000
  // Not while someone is about to press the button in it.
  const leave = () => {
    const busy = matchMedia('(hover: hover)').matches ? '.toast:is(:hover, :focus-within)' : '.toast:focus-within'
    if (Date.now() < until && document.querySelector(busy)) setTimeout(leave, 1500)
    else dismiss(id)
  }
  setTimeout(leave, (options.seconds ?? (action ? 8 : 5)) * 1000)
}

/** Stops what is about to happen, such as completing a task after its animation. */
export const pending = new Set<() => void>()

/** Undo the last thing that still can be, for the keyboard. */
export function undoLast(): boolean {
  const stop = [...pending].at(-1)
  if (stop) {
    stop()
    announce('Undone')
    return true
  }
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
  if (index >= 0) toasts.splice(index, 1)[0].ongone?.()
}

/** Nothing that was done before can be undone anymore. */
export function dismissUndo() {
  for (const { id } of toasts.filter(({ action }) => action?.label === 'Undo')) dismiss(id)
}

export const showError = (error: unknown) => toast((error as Error).message, { error: true })
