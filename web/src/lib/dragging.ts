// What happens on the page while a task is dragged. The library only knows about
// lists, so this adds what else a task can be dropped on: elements with `data-drop`,
// such as projects in the sidebar and folded sections.
import { moveTasks } from './actions'
import { clearSelection, targetsOf } from './selection.svelte'
import type { Task } from './types'

const root = document.documentElement
let over: HTMLElement | null = null
/** How fast the sidebar scrolls, when holding a task near its top or bottom. */
let speed = 0
let frame = 0

const EDGE = 40
function scroll() {
  document.querySelector('.app > aside')?.scrollBy(0, speed)
  // Something else is below the pointer now.
  if (speed) look()
  frame = speed ? requestAnimationFrame(scroll) : 0
}

function point(element: HTMLElement | null) {
  if (element === over) return
  over?.removeAttribute('data-over')
  element?.setAttribute('data-over', '')
  over = element
  root.toggleAttribute('data-over', !!element)
}
let at = { clientX: 0, clientY: 0 }
let pending = 0
function follow(event: MouseEvent | TouchEvent) {
  at = 'touches' in event ? event.touches[0] : event
  // Once per frame, as this takes a while on a page with a lot on it.
  pending ||= requestAnimationFrame(look)
}
function look() {
  pending = 0
  const { clientX, clientY } = at
  // What is dragged is on top of it.
  const element = document.elementsFromPoint(clientX, clientY).find((element) => !element.closest('#dnd-action-dragged-el'))
  point(element?.closest<HTMLElement>('[data-drop]') ?? null)
  const side = element?.closest('.app > aside')?.getBoundingClientRect()
  speed = !side ? 0 : clientY < side.top + EDGE ? -8 : clientY > side.bottom - EDGE ? 8 : 0
  if (speed && !frame) frame = requestAnimationFrame(scroll)
}

/** What is dragged is outside of the page, so it takes the tint of the project along. */
export function keepTint(element: HTMLElement | undefined) {
  const page = document.querySelector<HTMLElement>('main[data-tint]')
  if (!element || !page) return
  element.dataset.tint = page.dataset.tint
  for (const name of ['--look-hue', '--look-tint']) element.style.setProperty(name, page.style.getPropertyValue(name))
}

/** Where a task goes when it's dropped on this. */
export const dropPlace = (project: string, section?: string) => (section ? `${project}/${section}` : project)

export function startDragging() {
  root.toggleAttribute('data-dragging', true)
  addEventListener('mousemove', follow)
  addEventListener('touchmove', follow)
}

/** Returns whether the task was dropped on something other than a list, and moves it there. */
export function stopDragging(task?: Task) {
  removeEventListener('mousemove', follow)
  removeEventListener('touchmove', follow)
  if (pending) {
    cancelAnimationFrame(pending)
    look()
  }
  root.removeAttribute('data-dragging')
  speed = 0
  const place = over?.dataset.drop
  point(null)
  if (!place || !task) return false
  const [project_id, section_id = null] = place.split('/')
  const tasks = targetsOf(task)
  moveTasks(tasks, project_id, section_id)
  if (tasks.length > 1) clearSelection()
  return true
}

/**
 * For lists that are dragged in after holding for a moment. The library adds a click of its own
 * to a tap there, next to that of the browser, so everything would happen twice.
 */
export const realClicks = (list: HTMLElement) => {
  const check = (event: Event) => {
    if (event instanceof MouseEvent) return
    event.stopPropagation()
    // Safari would follow a link, by loading the page again.
    event.preventDefault()
  }
  list.addEventListener('click', check, true)
  return () => list.removeEventListener('click', check, true)
}

/** What a phone does when holding something, such as the menu of a link, shouldn't leave a drag hanging. */
export function endDrags() {
  addEventListener('contextmenu', (event) => { if (document.getElementById('dnd-action-dragged-el')) event.preventDefault() }, true)
  // The library only knows about letting go.
  addEventListener('touchcancel', ({ target }) => target?.dispatchEvent(new Event('touchend', { bubbles: true })))
}
