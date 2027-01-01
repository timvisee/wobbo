/** For a right click, or the menu key: where to open a menu. */
export const onContextMenu = (show: (at: { x: number; y: number }) => void) => (event: MouseEvent) => {
  // Holding something on a touch screen is for dragging it, or for what the browser does with it.
  if (!matchMedia('(hover: hover)').matches) return
  event.preventDefault()
  const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect()
  // With the keyboard there is no place to open it at.
  const at = event.clientX || event.clientY ? { x: event.clientX, y: event.clientY } : { x: left + 24, y: bottom }
  // Some systems do this while the button is still down. Releasing it would close the menu again in Firefox.
  if (event.buttons & 2) addEventListener('mouseup', () => setTimeout(() => show(at)), { once: true })
  else show(at)
}
