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

const REACHED = 'button:not(:disabled), a[href], input:not(:disabled), select, textarea'

/**
 * For a row or form that goes away by itself, such as once the server deleted it. When it had the focus, that
 * goes to what comes in its place.
 */
export function givesFocusBack(element: HTMLElement) {
  let had = false
  let index = 0
  let around: Element[] = []
  const enter = () => {
    had = true
    index = [...element.parentElement!.children].indexOf(element)
    around = []
    for (let each = element.parentElement; each && each !== document.body; each = each.parentElement) around.push(each)
  }
  // Some browsers also say this when it's taken off the page.
  const leave = () => setTimeout(() => { if (element.isConnected) had = element.contains(document.activeElement) })
  element.addEventListener('focusin', enter)
  element.addEventListener('focusout', leave)
  if (element.contains(document.activeElement)) enter()
  return () => {
    element.removeEventListener('focusin', enter)
    element.removeEventListener('focusout', leave)
    if (!had) return
    setTimeout(() => {
      if (!isLost()) return
      const left = around.find((each) => each.isConnected)
      if (!left || left.tagName === 'MAIN') return toContent()
      const near = left === around[0] ? left.children[Math.min(index, left.children.length - 1)] : left
      const next = near?.matches(REACHED) ? near : near?.querySelector(REACHED) ?? left.querySelector(REACHED)
      if (next) (next as HTMLElement).focus()
      else toContent()
    })
  }
}
