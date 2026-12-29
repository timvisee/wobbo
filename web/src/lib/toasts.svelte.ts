interface Toast {
  id: number
  text: string
  error: boolean
  /** Shows at a glance what was done. */
  icon?: 'check' | 'plus'
  action?: Action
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
  // Keep a few at most, so they never cover the page.
  toasts.splice(0, toasts.length - 2)
  toasts.push({ id, text, error: options.error ?? false, icon: options.icon, action })
  setTimeout(() => dismiss(id), (options.seconds ?? (action ? 8 : 5)) * 1000)
}

export function dismiss(id: number) {
  const index = toasts.findIndex((toast) => toast.id === id)
  if (index >= 0) toasts.splice(index, 1)
}

export const showError = (error: unknown) => toast((error as Error).message, { error: true })
