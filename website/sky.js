// The sky follows the clock, and the hills the season. Tap the sun or the house to move on.
{
  const root = document.documentElement, stage = document.getElementById('stage'), air = document.getElementById('air'), pen = air.getContext('2d')
  const calm = matchMedia('(prefers-reduced-motion: reduce)'), asked = new URLSearchParams(location.search)
  const LIGHTS = ['dawn', 'day', 'dusk', 'night'], SEASONS = ['winter', 'spring', 'summer', 'autumn']
  // The same hours as on the sign-in page.
  const lightAt = (hour) => (hour < 6 || hour >= 21 ? 'night' : hour < 9 ? 'dawn' : hour < 17 ? 'day' : 'dusk')
  const south = /^(Australia|Antarctica)\/|Auckland|Johannesburg|Sao_Paulo|Argentina|Buenos_Aires|Santiago|Montevideo|Asuncion|Maputo|Harare/.test(Intl.DateTimeFormat().resolvedOptions().timeZone ?? '')
  const now = new Date(), party = (now.getMonth() === 11 && now.getDate() === 31) || (now.getMonth() === 0 && now.getDate() === 1)
  let light = asked.has('hour') ? lightAt(+asked.get('hour')) : lightAt(now.getHours()), chosen = asked.has('hour')
  let season = SEASONS.includes(asked.get('season')) ? asked.get('season') : SEASONS[Math.floor(((now.getMonth() + 1 + (south ? 6 : 0)) % 12) / 3)]
  const show = () => { stage.dataset.light = light; root.dataset.season = season; bits = []; wake() }
  setInterval(() => { if (!chosen && light !== lightAt(new Date().getHours())) light = lightAt(new Date().getHours()), show() }, 60_000)

  let bits = [], rockets = [], frame = 0, last = 0, next = 0, slow = 0, less = 0, settled = 0, W = 0, H = 0, seen = true
  const any = (from, to) => from + Math.random() * (to - from)
  const KINDS = {
    winter: { count: 90, colors: ['#fff'], size: [1.4, 4], fall: [28, 75], sway: 16 },
    autumn: { count: 22, colors: ['#d9652b', '#e8a03a', '#b8432f', '#c98a3c'], size: [5, 9], fall: [35, 70], sway: 46, leaf: true },
    spring: { count: 26, colors: ['#ffd3de', '#fff0f4', '#ffb9cc'], size: [3.5, 6], fall: [22, 48], sway: 40, leaf: true },
  }
  const COLORS = ['#ffc94d', '#ffa566', '#8fd8b8', '#9db4ff', '#e3b3ff', '#fff']
  const bangs = () => party && (light === 'night' || light === 'dusk')
  const shown = () => seen && !document.hidden && air.style.opacity !== '0'
  const busy = () => shown() && !calm.matches && less < 3 && (KINDS[season] || bangs())
  // Right away, so that it's there along with the landscape.
  const wake = () => { if (!frame) last = 0, settled = performance.now() + 1500, draw(performance.now()) }
  function draw(time) {
    frame = 0
    if (!shown()) return
    const step = Math.min(0.04, (time - (last || time)) / 1000), much = Math.min(1.5, devicePixelRatio, Math.max(0.75, Math.sqrt(2_000_000 / (stage.clientWidth * stage.clientHeight || 1)))) / (less ? 2 : 1), kind = KINDS[season]
    // Half of the frames look the same, for half of the work.
    if (last && time - last < 28) return void (frame = requestAnimationFrame(draw))
    // Less of it on a device that can't keep up, and in the end it stands still.
    if (last && time > settled) slow = Math.max(0, slow + (time - last > 50 ? 1 : -0.25))
    if (slow >= 8) slow = 0, less++
    last = time
    if (air.width !== Math.round(stage.clientWidth * much) || air.height !== Math.round(stage.clientHeight * much)) {
      W = stage.clientWidth; H = stage.clientHeight
      air.width = Math.round(W * much); air.height = Math.round(H * much)
      bits = bits.filter(({ x, y }) => x <= W && y <= H)
    }
    pen.setTransform(much, 0, 0, much, 0, 0)
    pen.clearRect(0, 0, W, H)
    if (kind) {
      const count = Math.round(kind.count * Math.min(1.4, Math.max(0.45, W / 1200)) / (less ? 2 : 1))
      bits.length = Math.min(bits.length, count)
      while (bits.length < count) bits.push({ x: any(0, W), y: any(-20, H), size: any(...kind.size), fall: any(...kind.fall), at: any(0, 7), color: kind.colors[bits.length % kind.colors.length] })
      for (const bit of bits) {
        bit.at += step
        bit.y += bit.fall * step
        if (bit.y > H + 10) bit.y = -10, bit.x = any(0, W)
        const x = bit.x + Math.sin(bit.at * 1.1) * kind.sway
        pen.fillStyle = bit.color
        pen.globalAlpha = kind.leaf ? 0.95 : 0.85
        pen.beginPath()
        if (kind.leaf) pen.ellipse(x, bit.y, bit.size, bit.size * (0.25 + 0.3 * Math.abs(Math.sin(bit.at * 1.7))), Math.sin(bit.at) * 1.5, 0, 7)
        else pen.arc(x, bit.y, bit.size, 0, 7)
        pen.fill()
      }
    }
    // Snow can hang still in the air, but fireworks can't.
    if (bangs() && busy()) {
      next -= step
      if (next <= 0) {
        next = any(0.35, 1.1)
        rockets.push({ ...(W > 960 && Math.random() < 0.6 ? { x: any(0.05, 0.36) * W, top: any(0.3, 0.55) * H } : { x: any(0.08, 0.95) * W, top: any(0.5, 0.62) * H }), y: H * 0.85, color: COLORS[Math.floor(any(0, COLORS.length))], sparks: null, age: 0 })
      }
      rockets = rockets.filter((rocket) => {
        rocket.age += step
        if (!rocket.sparks) {
          rocket.y -= (rocket.y - rocket.top + 60) * 2.4 * step
          pen.globalAlpha = 0.9; pen.strokeStyle = rocket.color; pen.lineWidth = 2.5
          pen.beginPath(); pen.moveTo(rocket.x, rocket.y); pen.lineTo(rocket.x, rocket.y + 14); pen.stroke()
          if (rocket.y <= rocket.top) {
            const speed = any(190, 330)
            rocket.age = 0
            rocket.sparks = Array.from({ length: 44 }, (_, i) => { const way = (i / 44) * Math.PI * 2, fast = speed * (i % 2 ? 1 : 0.55); return { x: rocket.x, y: rocket.y, side: Math.cos(way) * fast, down: Math.sin(way) * fast } })
          }
          return true
        }
        const left = 1 - rocket.age / 1.7
        if (left <= 0) return false
        // One by one: a single path with all of them takes WebKit a second to draw.
        const thick = 2 + 3 * left
        pen.fillStyle = rocket.color; pen.globalAlpha = Math.min(1, left * 1.8)
        for (const spark of rocket.sparks) {
          const drag = Math.exp(-1.7 * step)
          spark.side *= drag; spark.down = spark.down * drag + 55 * step
          spark.x += spark.side * step; spark.y += spark.down * step
          const speed = Math.hypot(spark.side, spark.down) || 1, along = spark.side / speed * much, down = spark.down / speed * much
          pen.setTransform(along, down, -down, along, spark.x * much, spark.y * much)
          pen.fillRect(-speed * 0.1 - thick / 2, -thick / 2, speed * 0.1 + thick, thick)
        }
        pen.setTransform(much, 0, 0, much, 0, 0)
        return true
      })
    } else rockets = []
    pen.globalAlpha = 1
    if (busy()) frame = requestAnimationFrame(draw)
  }
  const house = [...stage.querySelectorAll('.land g')].find((part) => part.getAttribute('transform') === 'translate(430 664)')
  house.classList.add('house')
  const pass = (list, value) => list[(list.indexOf(value) + 1) % list.length]
  stage.querySelector('.sun').addEventListener('click', () => { chosen = true; light = pass(LIGHTS, light); show() })
  house.addEventListener('click', () => { season = pass(SEASONS, season); show() })
  const view = new IntersectionObserver(([entry]) => { seen = entry.isIntersecting; wake() })
  view.observe(stage)
  new MutationObserver(wake).observe(air, { attributeFilter: ['style'] })
  document.addEventListener('visibilitychange', wake)
  calm.addEventListener('change', wake)
  // How it is now doesn't have to fade in.
  stage.classList.add('still')
  show()
  requestAnimationFrame(() => requestAnimationFrame(() => stage.classList.remove('still')))
}
