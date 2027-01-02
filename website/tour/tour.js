// The switch for the device and the theme, and the larger pictures. Without this, the page
// shows a computer.
const root = document.documentElement
const find = (id) => document.getElementById(id)
const calm = matchMedia('(prefers-reduced-motion: reduce)')
const system = matchMedia('(prefers-color-scheme: dark)')
const large = find('large')
const bar = find('switch')
const stops = [...document.querySelectorAll('.stop')]
let open = null

const device = () => root.dataset.device
const isShown = (stop) => stop.dataset.on.split(' ').includes(device())
const shotOf = (stop) => stop.querySelector('.shot.always') ?? stop.querySelector(`.shot.${device()}`)

/** Change something without losing the place where someone is. */
function change(apply) {
  const middle = innerHeight / 2
  const places = [...document.querySelectorAll('.stop, .sign, .trio')].filter((place) => place.offsetParent)
  const distance = (place) => { const { top, bottom } = place.getBoundingClientRect(); return top > middle ? top - middle : bottom < middle ? middle - bottom : 0 }
  const near = places.sort((a, b) => distance(a) - distance(b))[0]
  const room = near?.closest('section')?.querySelector('.sign')
  const keep = () => {
    const before = near?.getBoundingClientRect().top
    apply()
    if (!near) return
    // It can be one that the other device doesn't have.
    if (near.offsetParent) scrollBy({ top: near.getBoundingClientRect().top - before, behavior: 'instant' })
    else room?.scrollIntoView({ behavior: 'instant', block: 'start' })
  }
  if (document.startViewTransition && !calm.matches && !large.open) document.startViewTransition(keep)
  else keep()
}

function show() {
  for (const input of document.querySelectorAll('input[type=radio]')) input.checked = input.value === device()
  if (open) enlarge(open)
}
function choose(next) {
  change(() => {
    root.dataset.device = next
    show()
  })
  const url = new URL(location.href)
  url.searchParams.set('on', next)
  history.replaceState(null, '', url)
}
for (const input of document.querySelectorAll('input[type=radio]')) {
  input.onchange = () => choose(input.value)
  // Not for a stop that is only there on one of them.
  input.closest('label').dataset.device = input.value
}

// One in the switch, and one with a larger picture.
const themes = document.querySelectorAll('.theme')
let dark = system.matches, isChosen = false
function paint() {
  for (const button of themes) button.setAttribute('aria-pressed', dark)
  if (!isChosen) return
  root.style.colorScheme = dark ? 'dark' : 'light'
  for (const source of document.querySelectorAll('source')) source.media = dark ? 'all' : 'not all'
}
for (const button of themes) button.onclick = () => {
  dark = !dark
  isChosen = true
  change(paint)
}
system.onchange = () => { if (!isChosen) { dark = system.matches; paint() } }

// Larger.
function enlarge(stop) {
  open = stop
  const picture = shotOf(stop).querySelector('picture').cloneNode(true)
  picture.querySelector('img').loading = 'eager'
  find('large-picture').replaceChildren(picture)
  find('large-title').textContent = stop.querySelector('h3').textContent
  find('large-text').textContent = stop.querySelector('.caption p').textContent
  for (const label of large.querySelectorAll('label')) label.hidden = stop.classList.contains('always') || !stop.dataset.on.split(' ').includes(label.dataset.device)
}
function step(by) {
  const all = stops.filter(isShown)
  enlarge(all[(all.indexOf(open) + by + all.length) % all.length])
}
document.querySelector('main').addEventListener('click', (event) => {
  const shot = event.target.closest('.shot')
  if (!shot || event.ctrlKey || event.metaKey || event.shiftKey || event.button) return
  event.preventDefault()
  enlarge(shot.closest('.stop'))
  large.showModal()
})
large.addEventListener('click', (event) => {
  const what = event.target.closest('button')?.dataset.do
  if (what === 'back') step(-1)
  else if (what === 'next') step(1)
  else if (what === 'close' || event.target === large || event.target.matches('.look, #large-picture')) large.close()
})
large.addEventListener('keydown', (event) => {
  // They choose a device there.
  if (event.target.matches('input')) return
  if (event.key === 'ArrowLeft') step(-1)
  if (event.key === 'ArrowRight') step(1)
})
let from = null
large.addEventListener('pointerdown', (event) => { from = event.pointerType === 'touch' ? event.clientX : null })
large.addEventListener('pointerup', (event) => {
  if (from !== null && Math.abs(event.clientX - from) > 50) step(event.clientX < from ? 1 : -1)
  from = null
})
large.addEventListener('close', () => {
  const stop = open
  open = null
  // Where someone ended up, which can be another one than where they began.
  stop?.scrollIntoView({ behavior: 'instant', block: 'center', inline: 'center' })
  if (stop) shotOf(stop).focus({ preventScroll: true })
})

// Wobbo walks through the house: to the room that someone points at, or just around.
const map = find('map')
const rooms = [...document.querySelectorAll('.in')]
function walk(house, id) {
  const [x, y] = house.querySelector(`[data-room="${id}"]`).dataset.spot.split(' ')
  house.querySelector('.dweller').style.transform = `translate(${x}px, ${y}px)`
}
const home = document.querySelector('.welcome .house')
const around = ['attic', 'wardrobe', 'window', 'living', 'desk', 'door', 'kitchen', 'cellar', 'workshop']
let at = 0, pointed = false
for (const link of home.querySelectorAll('a')) {
  const go = () => { pointed = true; at = around.indexOf(link.dataset.room); walk(home, link.dataset.room) }
  link.addEventListener('pointerenter', go)
  link.addEventListener('focus', go)
  link.addEventListener('pointerleave', () => { pointed = false })
  link.addEventListener('blur', () => { pointed = false })
}
setInterval(() => {
  if (pointed || calm.matches || document.hidden || !home.classList.contains('alive')) return
  at = (at + 1) % around.length
  walk(home, around[at])
}, 2400)

// The map has the room that is in the middle of the screen.
const inside = new Set()
const middle = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) inside[isIntersecting ? 'add' : 'delete'](target)
  const room = rooms.find((room) => inside.has(room))
  map.classList.toggle('on', !!room)
  map.inert = !room
  if (!room) return
  for (const link of map.querySelectorAll('a')) link.classList.toggle('here', link.dataset.room === room.id)
  walk(map, room.id)
}, { rootMargin: '-50% 0px -50% 0px' })
for (const room of rooms) middle.observe(room)

// The switch is only there with pictures that it changes: from those of the first room to the end of the last
// room that isn't the same everywhere.
const near = new Set()
const switched = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) near[isIntersecting ? 'add' : 'delete'](target)
  bar.classList.toggle('on', near.size > 0)
}, { rootMargin: '-15% 0px -25% 0px' })
document.querySelectorAll('.in:not(.same)').forEach((room, index) => switched.observe(index ? room : room.querySelector('.stops')))

// Drawings only move while they are in view.
const seen = new IntersectionObserver((entries) => { for (const { target, isIntersecting } of entries) target.classList.toggle('alive', isIntersecting) })
for (const drawing of document.querySelectorAll('.scene, .welcome .house, .keys .land')) seen.observe(drawing)

show()
paint()
bar.hidden = false
map.hidden = false
