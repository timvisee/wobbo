// Where the keyboard and screen readers continue when what had the focus is gone.

/** Nothing has the focus anymore. */
export const isLost = () => !document.activeElement || document.activeElement === document.body

/** Continue at the start of the page. */
export function toContent() {
  const main = document.querySelector('main')
  if (!main) return
  // Not all the time, or a click anywhere would take the focus from a task.
  main.tabIndex = -1
  main.focus({ preventScroll: true })
  main.addEventListener('blur', () => main.removeAttribute('tabindex'), { once: true })
}
