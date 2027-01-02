// The first screen is Wobbo's face from up close. Scrolling pulls the camera back.
{
  const root = document.documentElement, get = (id) => document.getElementById(id)
  const [show, stage, hello, land, camera, wobbo, tip, day, face] = ['show', 'stage', 'hello', 'land', 'camera', 'wobbo', 'tip', 'day', 'face'].map(get)
  const shade = wobbo.querySelector('.shade'), field = stage.querySelector('.try'), input = get('demo-input'), air = get('air'), buttons = hello.querySelector('.buttons')
  const calm = matchMedia('(prefers-reduced-motion: reduce)'), night = matchMedia('(prefers-color-scheme: dark)')
  const ramp = (x, from, to) => { const t = Math.min(1, Math.max(0, (x - from) / (to - from))); return t * t * (3 - 2 * t) }
  const mix = (a, b, t) => a + (b - a) * t
  const NS = 'http://www.w3.org/2000/svg'

  // The dark theme starts with the lights out: a copy in other colors, under the real one.
  const dark = day.cloneNode(true)
  dark.id = 'dark'
  dark.classList.add('night')
  day.before(dark)
  const clip = document.createElementNS(NS, 'clipPath'), lamp = document.createElementNS(NS, 'circle')
  clip.id = 'lamp'
  lamp.setAttribute('cx', 60)
  lamp.setAttribute('cy', 66)
  clip.append(lamp)
  land.prepend(clip)
  const bodies = [...land.querySelectorAll('.body')], looks = [...land.querySelectorAll('.look')]

  // Where the middle of the face is in the drawing, and how large Wobbo is there.
  const FACE = { x: 930, y: 748 }, SIZE = 2
  let start, shown = -1, frame
  function measure() {
    const box = land.getBoundingClientRect(), around = stage.getBoundingClientRect()
    const k = box.width / 1600, W = root.clientWidth, H = innerHeight, low = W > H && H <= 500, narrow = W <= 960 && !low
    // The width of the face on the screen, and where its middle is.
    // On a narrow screen it goes below the buttons, and partly below the screen when there is hardly room.
    const top = buttons.getBoundingClientRect().bottom - hello.getBoundingClientRect().top + 24
    const wide = narrow ? Math.min(W * 0.66, H * 0.36, Math.max(W * 0.4, H - top - 24)) : Math.min(W * (low ? 0.32 : 0.35), H * 0.72)
    const x = narrow ? W / 2 : W * (low ? 0.75 : 0.725), y = narrow ? Math.max(top + wide * 0.49, H - wide * 0.4 - H * 0.09) : H * 0.56
    const zoom = wide / 42 / (SIZE * k)
    const far = Math.hypot(Math.max(x, W - x), Math.max(y, H - y))
    start = { x: (x - (box.left - around.left)) / k, y: 440 + (y - (box.top - around.top)) / k, zoom, body: (far / (35 * (wide / 42))) * 1.12, H }
    shown = -1
    ask()
    stage.classList.add('set')
  }

  /** Shows as many whole tasks as fit above the house, or above Wobbo on a small screen. The next one peeks out, to scroll to. */
  const list = get('demo-list'), card = list.closest('.demo')
  function fit() {
    let top = 0
    for (let part = list; part && part !== stage; part = part.offsetParent) top += part.offsetTop
    const scene = land.getBoundingClientRect().width, free = parseFloat(getComputedStyle(stage).minHeight) - top - parseFloat(getComputedStyle(card).paddingBottom)
    const rows = [...list.children].map((row) => row.offsetHeight), two = (rows[0] ?? 0) + (rows[1] ?? 0)
    const room = Math.max(free - scene * 0.215, Math.min(two, free - scene * 0.155))
    let height = rows[0] ?? 0, count = 1
    while (count < rows.length && height + rows[count] <= room) height += rows[count++]
    if (count < rows.length) height += Math.max(12, Math.min(38, free - scene * 0.15 - height))
    list.style.maxHeight = `${height}px`
    more(height)
  }
  /** Fades the sides where there is more to scroll to. */
  const fade = (part, before, after) => {
    // Browsers can stop a part of a pixel before the end.
    for (const [side, left] of [['--before', before], ['--after', after]]) part.style.setProperty(side, `${left < 2 ? 0 : Math.min(44, left)}px`)
  }
  const more = (height) => fade(list, list.scrollTop, list.scrollHeight - list.scrollTop - height)
  const examples = get('demo-examples'), pills = () => fade(examples, examples.scrollLeft, examples.scrollWidth - examples.clientWidth - examples.scrollLeft)
  examples.addEventListener('scroll', pills, { passive: true })
  new ResizeObserver(pills).observe(examples)
  list.addEventListener('scroll', () => more(list.clientHeight), { passive: true })
  new MutationObserver(fit).observe(list, { childList: true })
  // The text may take more lines with the real fonts.
  document.fonts.ready.then(() => { fit(); if (!calm.matches) measure() })

  // What changes while he cheers, from a smile to a laugh.
  const points = (text) => text.split(' ').map(Number)
  const blend = (from, to, t) => from.map((value, i) => mix(value, to[i], t).toFixed(2))
  const LEFT = [points('27 70 16 74 14 84'), points('28 60 15 53 13 38')], RIGHT = [points('92 64 105 59 108 44'), points('92 60 105 53 107 38')]
  const MOUTH = [points('43 74 51 86 69 86 77 74 69 86 51 86 43 74'), points('44 71 54 71 66 71 76 71 76 95 44 95 44 71')]
  const all = (name) => [...land.querySelectorAll(name)]
  const [lefts, rights, mouths, tongues] = ['.left', '.right', '.mouth', '.tongue'].map(all)
  const COLORS = ['#ffc94d', '#4fb286', '#6c8cf5', '#fff', '#ffa566', '#b98af0']
  let joy = 0, want = 0, jump = -1, high = 0, squash = 0, sparks = []

  /** Moves all of that a bit further, and returns whether there is more to come. */
  function feel(step) {
    joy = want > joy ? Math.min(want, joy + step * 5) : Math.max(want, joy - step * 2.2)
    if (jump >= 0) {
      jump += step
      const up = (jump - 0.13) / 0.5, down = jump - 0.63
      // Crouches, jumps, and lands softly.
      high = up > 0 && up < 1 ? 4 * 25 * up * (1 - up) : 0
      if (up <= 0) squash = 0.15 * Math.sin((jump / 0.13) * (Math.PI / 2))
      else if (up < 1) squash = mix(0.15, -0.09, Math.min(1, up * 5)) * (1 - up) + 0.02 * up
      else squash = 0.17 * Math.exp(-6 * down) * Math.sin(15 * down + 0.12)
      if (down > 0.9) jump = -1, squash = 0
    }
    const smile = joy * joy * (3 - 2 * joy), back = smile + 0.12 * Math.sin(joy * Math.PI)
    // Waves with both arms while they are up.
    const wave = Math.sin(performance.now() / 75) * 3.2 * smile * (calm.matches ? 0 : 1)
    const arm = (paths, [from, to], side) => { const [a, b, c, d, e, f] = blend(from, to, back).map(Number); for (const path of paths) path.setAttribute('d', `M${a} ${b}Q${c} ${d} ${(e + wave * side).toFixed(2)} ${f}`) }
    arm(lefts, LEFT, -1)
    arm(rights, RIGHT, 1)
    const m = blend(...MOUTH, smile)
    for (const mouth of mouths) {
      mouth.setAttribute('d', `M${m[0]} ${m[1]}C${m.slice(2, 8).join(' ')}C${m.slice(8).join(' ')}`)
      mouth.style.strokeWidth = mix(6.2, 4, smile)
    }
    for (const tongue of tongues) tongue.style.opacity = Math.max(0, smile * 2 - 1)
    sparks = sparks.filter((spark) => {
      spark.age += step
      spark.down += 150 * step
      spark.x += spark.side * step
      spark.y += spark.down * step
      spark.turn += spark.spin * step
      const left = 1 - spark.age / spark.life
      if (left <= 0) return spark.line.remove(), false
      spark.line.setAttribute('transform', `translate(${spark.x} ${spark.y}) rotate(${spark.turn}) scale(${Math.min(1, left * 2.5)})`)
      return true
    })
    return joy !== want || joy > 0 || jump >= 0 || sparks.length > 0
  }
  function burst() {
    for (let i = 0; i < 16; i++) {
      const way = ((i + Math.random()) / 16 - 0.5) * 2.5, fast = 75 + Math.random() * 55, line = document.createElementNS(NS, 'path')
      line.setAttribute('d', i % 3 ? 'M0-2.5V2.5' : 'M0 0h.1')
      line.setAttribute('stroke', COLORS[i % COLORS.length])
      line.setAttribute('transform', 'scale(0)')
      get('sparks').append(line)
      sparks.push({ line, x: 60 + Math.sin(way) * 34, y: 40 - Math.cos(way) * 18, side: Math.sin(way) * fast, down: -Math.cos(way) * fast, turn: (way * 180) / Math.PI, spin: (Math.random() - 0.5) * 500, age: 0, life: 0.9 + Math.random() * 0.5 })
    }
  }

  // A toy that always comes back up.
  let angle = 0, speed = 0, held = null, last = 0, scrolled = scrollY
  function draw(now) {
    frame = 0
    const step = Math.min(0.032, (now - last) / 1000 || 0.016)
    last = now
    if (calm.matches) return feel(step) ? ask() : (last = 0)
    const goal = Math.min(1, Math.max(0, (scrollY - show.offsetTop) / (start.H * 1.15)))
    // Follows the wheel of a mouse smoothly.
    const p = shown < 0 || Math.abs(goal - shown) < 0.0005 ? goal : mix(shown, goal, 1 - Math.exp(-step * 14))
    if (p > 0.6) speed += Math.max(-60, Math.min(60, scrollY - scrolled)) * step * (p < 1 ? 7 : 1.6)
    scrolled = scrollY
    if (held === null) {
      speed += (-85 * angle - 3.2 * speed) * step
      angle += speed * step
    } else {
      speed = (held - angle) / 0.05
      angle = mix(angle, held, 0.4)
    }
    if (p !== shown) place(p)
    const busy = feel(step)
    // Wider when he is lower, from the ground up.
    tip.setAttribute('transform', `translate(${angle * 0.34} ${-high}) rotate(${angle} 60 100) translate(60 105) scale(${1 + squash * 0.8} ${1 - squash}) translate(-60 -105)`)
    shade.setAttribute('transform', `translate(60 106) scale(${1 - high / 60}) translate(-60 -106)`)
    shown = p
    if (busy || p !== goal || held !== null || Math.abs(angle) > 0.03 || Math.abs(speed) > 0.2) ask()
    else last = 0
  }
  const ask = () => (frame ||= requestAnimationFrame(draw))

  function place(p) {
    const e = ramp(p, 0, 1), zoom = start.zoom ** (1 - e)
    camera.setAttribute('transform', `translate(${mix(start.x, FACE.x, e)} ${mix(start.y, FACE.y, e)}) scale(${zoom}) translate(${-FACE.x} ${-FACE.y})`)
    // His skin fills the screen, until its edges come into view.
    const size = Math.max(1, start.body) ** (1 - ramp(p, 0.24, 0.84))
    for (const body of bodies) body.setAttribute('transform', `translate(60 66) scale(${size}) translate(-60 -66)`)
    const lights = night.matches ? ramp(p, 0.1, 0.62) : 1
    dark.style.display = lights === 1 ? 'none' : ''
    if (lights === 1) day.removeAttribute('clip-path')
    else {
      day.setAttribute('clip-path', 'url(#lamp)')
      lamp.setAttribute('r', lights * 90 * size)
    }
    hello.style.opacity = 1 - ramp(p, 0.08, 0.3)
    hello.style.visibility = p > 0.32 ? 'hidden' : ''
    stage.classList.toggle('close', p < 0.2)
    // Along with the first of the landscape, instead of in front of his face.
    if (air) air.style.opacity = ramp(p, 0.2, 0.34)
    const there = ramp(p, 0.74, 1)
    field.style.opacity = there
    field.style.transform = there === 1 ? '' : `translateY(${(1 - there) * 40}px)`
    field.style.visibility = there ? '' : 'hidden'
    stage.classList.toggle('ready', there > 0.6)
  }

  /** Looks at a point on the screen, with the eye of the drawing that is shown. */
  function lookAt(x, y) {
    const moving = root.classList.contains('moving')
    const box = (moving ? day.querySelector('.blink') : face).getBoundingClientRect()
    const dx = x - (box.left + box.width * (moving ? 0.5 : 0.305)), dy = y - (box.top + box.height * (moving ? 0.5 : 0.327))
    const away = Math.hypot(dx, dy) || 1, much = Math.min(1, away / 260) / away
    for (const look of looks) look.style.transform = `translate(${dx * much * 2.4}px, ${dy * much * 2.4}px)`
    if (!moving) get('look').style.transform = `translate(${dx * much * 26}px, ${dy * much * 26}px)`
  }
  if (matchMedia('(hover: hover)').matches) addEventListener('pointermove', ({ clientX, clientY }) => calm.matches || lookAt(clientX, clientY), { passive: true })

  // Push him over.
  tip.addEventListener('pointerdown', (event) => {
    if (!stage.classList.contains('ready')) return
    event.preventDefault()
    const from = event.clientX, at = angle, wide = wobbo.getBoundingClientRect().width
    tip.setPointerCapture(event.pointerId)
    held = at
    const move = ({ clientX }) => { const turn = ((clientX - from) / wide) * 75 + at; held = 72 * Math.tanh(turn / 72); ask() }
    const stop = () => { held = null; tip.removeEventListener('pointermove', move); ask() }
    tip.addEventListener('pointermove', move)
    for (const name of ['pointerup', 'pointercancel']) tip.addEventListener(name, stop, { once: true })
    ask()
  })

  // Happy about every task that is added or done.
  let timer
  function cheer() {
    want = 1
    clearTimeout(timer)
    timer = setTimeout(() => { want = 0; ask() }, 1500)
    if (!calm.matches) {
      if (jump < 0 || jump > 0.63) jump = 0
      setTimeout(burst, 170)
      speed += Math.random() < 0.5 ? 35 : -35
    }
    ask()
  }
  get('demo').addEventListener('submit', cheer)
  get('demo-list').addEventListener('click', ({ target }) => target.closest('.done') && cheer())
  input.addEventListener('input', () => { const box = input.getBoundingClientRect(); if (!calm.matches) lookAt(box.left + Math.min(box.width, input.value.length * 9), box.bottom) })
  // Someone who gets here with the keyboard has to see it.
  field.addEventListener('focusin', () => { if (root.classList.contains('moving') && shown < 0.95) scrollTo({ top: show.offsetTop + start.H * 1.2 }) })

  function mode() {
    root.classList.toggle('moving', !calm.matches)
    if (!calm.matches) return measure()
    camera.removeAttribute('transform')
    for (const body of bodies) body.removeAttribute('transform')
    day.removeAttribute('clip-path')
    dark.style.display = 'none'
    for (const part of [hello, field, air]) part.removeAttribute('style')
  }
  calm.addEventListener('change', mode)
  night.addEventListener('change', () => calm.matches || measure())
  addEventListener('scroll', () => { if (!calm.matches && start) ask() }, { passive: true })
  // Not when only the bars of a mobile browser move.
  let width = 0, height = 0
  const sizes = new ResizeObserver(() => {
    if (root.clientWidth !== width || Math.abs(stage.clientHeight - height) >= 2) fit()
    if (calm.matches || (root.clientWidth === width && Math.abs(stage.clientHeight - height) < 2)) return
    width = root.clientWidth
    height = stage.clientHeight
    measure()
  })
  mode()
  sizes.observe(stage)
}
