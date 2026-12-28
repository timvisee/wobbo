interface Toast {
  id: number
  text: string
  error: boolean
  undo?: () => void
}

export const toasts = $state<Toast[]>([])
let lastToast = 0

export function toast(text: string, options: { error?: boolean; undo?: () => void } = {}) {
  const id = ++lastToast
  // Keep a few at most, so they never cover the page.
  toasts.splice(0, toasts.length - 2)
  toasts.push({ id, text, error: options.error ?? false, undo: options.undo })
  setTimeout(() => dismiss(id), options.undo ? 8000 : 5000)
}

export function dismiss(id: number) {
  const index = toasts.findIndex((toast) => toast.id === id)
  if (index >= 0) toasts.splice(index, 1)
}

export const showError = (error: unknown) => toast((error as Error).message, { error: true })
