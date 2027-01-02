<script lang="ts">
  // What falls from the sky in a season, and fireworks. The start page of the website has the same, in website/sky.js.
  import { onMount, untrack } from 'svelte'
  import type { Season } from '../lib/season'

  let { season, fireworks = false }: { season: Season; fireworks?: boolean } = $props()

  type Kind = { count: number; colors: string[]; size: [number, number]; fall: [number, number]; sway: number; leaf?: boolean }
  const KINDS: Partial<Record<Season, Kind>> = {
    winter: { count: 90, colors: ['#fff'], size: [1.4, 4], fall: [28, 75], sway: 16 },
    spring: { count: 26, colors: ['#ffd3de', '#fff0f4', '#ffb9cc'], size: [3.5, 6], fall: [22, 48], sway: 40, leaf: true },
    autumn: { count: 22, colors: ['#d9652b', '#e8a03a', '#b8432f', '#c98a3c'], size: [5, 9], fall: [35, 70], sway: 46, leaf: true },
  }
  const COLORS = ['#ffc94d', '#ffa566', '#8fd8b8', '#9db4ff', '#e3b3ff', '#fff']
  type Spark = { x: number; y: number; side: number; down: number }

  let canvas = $state<HTMLCanvasElement>()
  let bits: { x: number; y: number; size: number; fall: number; at: number; color: string }[] = []
  let rockets: { x: number; y: number; top: number; age: number; color: string; sparks?: Spark[] }[] = []
  let calm: MediaQueryList | undefined
  let frame = 0
  let last = 0
  let next = 0
  /** Rises with every slow frame. */
  let slow = 0
  /** Half as much with every step, for a device that can't keep up. After the last one it stands still. */
  let less = 0
  const LEAST = 2
  /** Opening a page takes a moment, which says nothing about how fast this is. */
  let settled = 0
  let seen = true
  let width = 0
  let height = 0
  const any = (from: number, to: number) => from + Math.random() * (to - from)
  const oneOf = <T,>(list: T[]) => list[Math.floor(any(0, list.length))]
  const busy = () => seen && !document.hidden && !calm?.matches && less <= LEAST && (!!KINDS[season] || fireworks)

  function wake() {
    if (frame || !canvas || !calm) return
    last = 0
    settled = performance.now() + 1500
    // Right away, so that it's there along with the landscape.
    draw(performance.now())
  }

  function draw(time: number) {
    frame = 0
    if (!seen || document.hidden) return
    // Half of the frames look the same, for half of the work.
    if (last && time - last < 28) {
      frame = requestAnimationFrame(draw)
      return
    }
    const pen = canvas?.getContext('2d')
    if (!canvas || !pen) return
    const step = Math.min(0.04, (time - (last || time)) / 1000)
    // Nobody sees more detail than this in something that moves, but a large screen has a lot to fill.
    const area = canvas.clientWidth * canvas.clientHeight
    const scale = Math.min(1.5, devicePixelRatio, Math.max(0.75, Math.sqrt(2_000_000 / (area || 1)))) / 2 ** Math.min(1, less)
    if (last && time > settled) slow = Math.max(0, slow + (time - last > 50 ? 1 : -0.25))
    if (slow >= 8) {
      slow = 0
      less++
    }
    last = time
    if (canvas.width !== Math.round(canvas.clientWidth * scale) || canvas.height !== Math.round(canvas.clientHeight * scale)) {
      width = canvas.clientWidth
      height = canvas.clientHeight
      canvas.width = Math.round(width * scale)
      canvas.height = Math.round(height * scale)
      // What is there already stays in place when there is only less detail.
      bits = bits.filter(({ x, y }) => x <= width && y <= height)
    }
    pen.setTransform(scale, 0, 0, scale, 0, 0)
    pen.clearRect(0, 0, width, height)
    const kind = KINDS[season]
    if (kind) fall(pen, kind, step)
    const moves = busy()
    // Snow can hang still in the air, but fireworks can't.
    if (fireworks && moves) light(pen, step, scale)
    pen.globalAlpha = 1
    if (moves) frame = requestAnimationFrame(draw)
  }

  function fall(pen: CanvasRenderingContext2D, kind: Kind, step: number) {
    const count = Math.round(kind.count * Math.min(1.4, Math.max(0.25, Math.sqrt((width * height) / 960_000))) / 2 ** Math.min(1, less))
    bits.length = Math.min(bits.length, count)
    while (bits.length < count) bits.push({ x: any(0, width), y: any(-20, height), size: any(...kind.size), fall: any(...kind.fall), at: any(0, 7), color: oneOf(kind.colors) })
    pen.globalAlpha = kind.leaf ? 0.95 : 0.85
    for (const bit of bits) {
      bit.at += step
      bit.y += bit.fall * step
      if (bit.y > height + 10) {
        bit.y = -10
        bit.x = any(0, width)
      }
      const x = bit.x + Math.sin(bit.at * 1.1) * kind.sway
      pen.fillStyle = bit.color
      pen.beginPath()
      if (kind.leaf) pen.ellipse(x, bit.y, bit.size, bit.size * (0.25 + 0.3 * Math.abs(Math.sin(bit.at * 1.7))), Math.sin(bit.at) * 1.5, 0, 7)
      else pen.arc(x, bit.y, bit.size, 0, 7)
      pen.fill()
    }
  }

  function light(pen: CanvasRenderingContext2D, step: number, scale: number) {
    next -= step
    if (next <= 0) {
      next = any(0.5, 1.4)
      // Next to the form, or above it on a phone.
      const beside = width > 860
      rockets.push({ x: any(0.05, beside ? 0.6 : 0.95) * width, y: height * (beside ? 0.75 : 0.5), top: (beside ? any(0.25, 0.55) : any(0.08, 0.24)) * height, age: 0, color: oneOf(COLORS) })
    }
    rockets = rockets.filter((rocket) => {
      rocket.age += step
      pen.fillStyle = rocket.color
      if (!rocket.sparks) {
        rocket.y -= (rocket.y - rocket.top + 60) * 2.4 * step
        pen.globalAlpha = 0.9
        pen.fillRect(rocket.x - 1.25, rocket.y, 2.5, 14)
        if (rocket.y <= rocket.top) {
          const speed = width > 860 ? any(190, 330) : any(110, 180)
          rocket.age = 0
          rocket.sparks = Array.from({ length: 44 }, (_, i) => {
            const angle = (i / 44) * Math.PI * 2
            const fast = speed * (i % 2 ? 1 : 0.55)
            return { x: rocket.x, y: rocket.y, side: Math.cos(angle) * fast, down: Math.sin(angle) * fast }
          })
        }
        return true
      }
      const left = 1 - rocket.age / 1.7
      if (left <= 0) return false
      // One by one: a single path with all of them takes WebKit a second to draw.
      const thick = 2 + 3 * left
      const drag = Math.exp(-1.7 * step)
      pen.globalAlpha = Math.min(1, left * 1.8)
      for (const spark of rocket.sparks) {
        spark.side *= drag
        spark.down = spark.down * drag + 55 * step
        spark.x += spark.side * step
        spark.y += spark.down * step
        const speed = Math.hypot(spark.side, spark.down) || 1
        const along = (spark.side / speed) * scale
        const down = (spark.down / speed) * scale
        pen.setTransform(along, down, -down, along, spark.x * scale, spark.y * scale)
        pen.fillRect(-speed * 0.1 - thick / 2, -thick / 2, speed * 0.1 + thick, thick)
      }
      pen.setTransform(scale, 0, 0, scale, 0, 0)
      return true
    })
  }

  $effect(() => {
    void [season, fireworks]
    bits = []
    rockets = []
    less = slow = 0
    untrack(wake)
  })
  onMount(() => {
    calm = matchMedia('(prefers-reduced-motion: reduce)')
    calm.addEventListener('change', wake)
    // Not while it's scrolled out of sight.
    const view = new IntersectionObserver((entries) => {
      const now = entries.at(-1)!.isIntersecting
      if (now === seen) return
      seen = now
      wake()
    })
    view.observe(canvas!)
    wake()
    return () => {
      view.disconnect()
      calm?.removeEventListener('change', wake)
      cancelAnimationFrame(frame)
    }
  })
</script>

<svelte:document onvisibilitychange={wake} />
<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
</style>
