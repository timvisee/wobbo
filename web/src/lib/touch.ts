// Gestures and other things that only matter on phones.

import { keep } from './keep'
import { toast } from './toasts.svelte'

/** Holding this long picks something up to drag it, see TaskList. */
const HOLD_MS = 250
/** From the edges, phones go back. */
const EDGE = 24

/** When something last scrolled. A finger that stops that isn't there to swipe. */
let scrolledAt = -Infinity
addEventListener('scroll', () => (scrolledAt = performance.now()), { capture: true, passive: true })

const buzz = () => navigator.vibrate?.(8)

export interface Swipe {
  /** How far to the right, or the left when negative. */
  x: number
  /** Far enough to do something on release. */
  armed: boolean
}

/** Swipe to the side. Up and down is left to the browser, which scrolls. */
export function swipes(allowed: () => boolean, onmove: (swipe: Swipe | null) => void, ondone: (right: boolean) => void, { mouse = false, about = 'swiped' }: { /** With a mouse too. */ mouse?: boolean; /** How to remember that someone knows this. */ about?: string } = {}) {
  return (element: HTMLElement) => {
    let start: { id: number; x: number; y: number; at: number; width: number } | undefined
    let swipe: Swipe | null = null
    let ended = 0
    const stop = () => {
      start = undefined
      if (swipe) onmove((swipe = null))
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', up)
      removeEventListener('pointercancel', stop)
    }
    const down = (event: PointerEvent) => {
      // A second finger is for something else.
      if (start) return stop()
      const byMouse = event.pointerType === 'mouse'
      if ((byMouse && (!mouse || event.button)) || !allowed()) return
      if (!byMouse && (event.clientX < EDGE || event.clientX > innerWidth - EDGE)) return
      if (performance.now() - scrolledAt < 120) return
      // With a menu open, this only closes that.
      if (document.querySelector('[popover=auto]:popover-open')) return
      start = { id: event.pointerId, x: event.clientX, y: event.clientY, at: event.timeStamp, width: element.offsetWidth }
      addEventListener('pointermove', move)
      addEventListener('pointerup', up)
      addEventListener('pointercancel', stop)
    }
    const move = (event: PointerEvent) => {
      if (!start || event.pointerId !== start.id) return
      const x = event.clientX - start.x, y = Math.abs(event.clientY - start.y)
      if (!swipe) {
        if (Math.max(Math.abs(x), y) < 12) return
        // A thumb that scrolls goes a bit to the side too.
        if (Math.abs(x) < y * 2 || (event.pointerType !== 'mouse' && event.timeStamp - start.at > HOLD_MS)) return stop()
      }
      // Gone up or down after all.
      if (y > 70) return stop()
      const armed = Math.abs(x) > Math.min(110, start.width * 0.3)
      if (armed && !swipe?.armed) buzz()
      onmove((swipe = { x, armed }))
    }
    const up = (event: PointerEvent) => {
      if (event.pointerId !== start?.id) return
      const last = swipe
      if (last) ended = event.timeStamp
      stop()
      if (!last?.armed) return
      keep(about, 'yes')
      ondone(last.x > 0)
    }
    /** Letting go is not a tap. */
    const click = (event: MouseEvent) => {
      // What opens because of it can be tapped right away.
      if (!ended || event.timeStamp - ended > 80 || (event.target as Element).closest('[popover]')) return
      event.preventDefault()
      event.stopPropagation()
    }
    element.addEventListener('pointerdown', down)
    element.addEventListener('click', click, true)
    return () => {
      stop()
      element.removeEventListener('pointerdown', down)
      element.removeEventListener('click', click, true)
    }
  }
}

/** Mentions swiping once, to someone who checks off tasks without it. */
export function suggestSwiping() {
  // Not over an open task, where there are things to read and press.
  if (localStorage.getItem('swiped') || document.querySelector('dialog[open]') || !matchMedia('(hover: none)').matches) return
  keep('swiped', 'told')
  toast('You can also swipe a task: right to complete it, left to pick a date', { action: { label: 'Got it', run: () => {} }, seconds: 12 })
}

/** Pull a dialog down to close it, from anywhere that isn't scrolled. */
export function pullsDown(dialog: HTMLDialogElement) {
  let start: { x: number; y: number; at: number } | undefined
  let pulled = 0
  let last = { y: 0, at: 0, speed: 0 }
  const scrolled = (element: Element | null): boolean => !!element && dialog.contains(element) && (element.scrollTop > 0 || scrolled(element.parentElement))
  const down = (event: TouchEvent) => {
    start = undefined
    // A second finger ends it.
    if (pulled) {
      dialog.style.transition = dialog.style.translate = ''
      pulled = 0
    }
    const target = event.target as Element
    if (event.touches.length > 1 || !matchMedia('(max-width: 760px)').matches || scrolled(target)) return
    // A text that has the focus is for selecting, and the others drag by themselves.
    if (target === document.activeElement && target.matches('input, textarea') || target.closest('[popover], input[type=range], select')) return
    const { clientX: x, clientY: y } = event.touches[0]
    // While typing only from the top, so that a text isn't lost by accident.
    if (dialog.contains(document.activeElement) && document.activeElement!.matches('input, textarea') && y > dialog.getBoundingClientRect().top + 44) return
    start = { x, y, at: event.timeStamp }
    pulled = 0
    last = { y, at: event.timeStamp, speed: 0 }
  }
  const move = (event: TouchEvent) => {
    if (!start) return
    const { clientX, clientY } = event.touches[0]
    const y = clientY - start.y
    if (!pulled) {
      const x = Math.abs(clientX - start.x)
      if (Math.max(x, Math.abs(y)) < 6) return
      if (y < x * 1.5 || event.timeStamp - start.at > HOLD_MS || !event.cancelable) return void (start = undefined)
    }
    event.preventDefault()
    pulled = Math.max(1, y)
    const passed = event.timeStamp - last.at
    if (passed > 0) last = { y: clientY, at: event.timeStamp, speed: (clientY - last.y) / passed }
    dialog.style.transition = 'none'
    dialog.style.translate = `0 ${pulled}px`
  }
  const up = (event: TouchEvent) => {
    if (!start || !pulled) return void (start = undefined)
    start = undefined
    const fast = last.speed > 0.6 && event.timeStamp - last.at < 60
    const close = event.type === 'touchend' && (pulled > Math.min(140, dialog.offsetHeight * 0.4) || (fast && pulled > 30))
    dialog.style.transition = ''
    pulled = 0
    if (!close) return void (dialog.style.translate = '')
    const finish = () => dialog.open && dialog.close()
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return finish()
    dialog.style.translate = '0 100dvh'
    setTimeout(() => {
      finish()
      // Some stay open, such as to show what comes next.
      dialog.style.translate = ''
    }, 170)
  }
  dialog.addEventListener('touchstart', down, { passive: true })
  dialog.addEventListener('touchmove', move, { passive: false })
  dialog.addEventListener('touchend', up)
  dialog.addEventListener('touchcancel', up)
}

/** The back button closes what is on top, if that isn't a page of its own. Says whether it did. */
export function closeTop(taskOpen: boolean) {
  const menu = [...document.querySelectorAll<HTMLElement>('[popover]:popover-open:not([role=status])')].at(-1)
  if (menu) {
    menu.hidePopover()
    return true
  }
  const open = [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')]
  // Those of the server being closed can't be closed.
  const dialog = open.length > (taskOpen ? 1 : 0) ? open.at(-1) : undefined
  if (dialog && !dialog.hasAttribute('aria-labelledby')) {
    dialog.close()
    return true
  }
  const drawer = open.length ? null : document.querySelector<HTMLElement>('.app > .backdrop')
  drawer?.click()
  return !!drawer
}

/** iOS puts the keyboard on top of the page, instead of making the page smaller. */
export function followKeyboard() {
  const view = window.visualViewport
  if (!view) return
  const update = () => {
    const covered = view.scale > 1.01 ? 0 : innerHeight - view.height - view.offsetTop
    document.body.style.setProperty('--keyboard', `${covered > 80 ? Math.round(covered) : 0}px`)
  }
  view.addEventListener('resize', update)
  view.addEventListener('scroll', update)
}

/** The color of a sky at the top of the page, if there is one. */
let sky: string | undefined
/** For a drawing with a sky, as long as that is at the top. */
export const skyAtTop = (color: string) => (element: Element) => {
  const set = (next: string | undefined) => {
    sky = next
    colorStatusBar()
  }
  const observer = new IntersectionObserver((entries) => set(entries.at(-1)!.isIntersecting ? color : undefined), { rootMargin: '0px 0px -98% 0px' })
  observer.observe(element)
  return () => {
    observer.disconnect()
    set(undefined)
  }
}

/**
 * Firefox on Android colors the bars of an installed app by its manifest only, and
 * from the next start on. iOS may use it while the app starts. Others follow the page.
 */
const byManifest = /Android.*Firefox|iPhone|iPad/.test(navigator.userAgent)

/** The bar with the time gets the color of the page below it. */
export function colorStatusBar() {
  const meta = document.querySelector<HTMLMetaElement>('meta[name=theme-color]')
  const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d')
  if (!meta || !canvas) return
  // Not every browser knows the newest ways to write a color here.
  const color = (element: Element) => {
    canvas.clearRect(0, 0, 1, 1)
    canvas.fillStyle = getComputedStyle(element).backgroundColor
    canvas.fillRect(0, 0, 1, 1)
    return [...canvas.getImageData(0, 0, 1, 1).data]
  }
  const main = document.querySelector('.app > main')
  let [r, g, b, a] = color(main ?? document.documentElement)
  if (a < 255) [r, g, b] = color(document.documentElement)
  const dark = r * 0.3 + g * 0.59 + b * 0.11 < 128
  meta.content = sky ?? `#${[r, g, b].map((part) => part.toString(16).padStart(2, '0')).join('')}`
  // There was one for each theme, for until this runs.
  meta.removeAttribute('media')
  for (const other of document.querySelectorAll('meta[name=theme-color]')) if (other !== meta) other.remove()

  const manifest = document.querySelector<HTMLLinkElement>('link[rel=manifest]')
  const href = dark ? '/manifest-dark.webmanifest' : '/manifest.webmanifest'
  if (byManifest && manifest && manifest.getAttribute('href') !== href) manifest.setAttribute('href', href)
}

let stopIgnoring = () => {}
/** Something else opened, which is there to be clicked. */
export const allowClicks = () => stopIgnoring()

/** The second half of a double tap isn't for what was under a dialog that closed. */
export function ignoreRepeat(first: MouseEvent | undefined) {
  // Zero for the keyboard.
  if (!first?.detail || performance.now() - first.timeStamp > 100) return
  const ignore = (event: MouseEvent) => {
    if (!event.detail || Math.hypot(event.clientX - first.clientX, event.clientY - first.clientY) > 24) return
    event.preventDefault()
    event.stopImmediatePropagation()
  }
  const stop = () => {
    removeEventListener('click', ignore, true)
    removeEventListener('keydown', stop, true)
  }
  stopIgnoring()
  stopIgnoring = stop
  addEventListener('click', ignore, true)
  // Going on with the keyboard means that this was it.
  addEventListener('keydown', stop, true)
  setTimeout(stop, 350)
}
