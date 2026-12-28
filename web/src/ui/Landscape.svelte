<script lang="ts" module>
  // Sky from top to bottom, hills from far to near, and what the sun looks like.
  const LIGHT = {
    night: { sky: ['#0d1730', '#22335c', '#43507d'], hills: ['#2c3a63', '#1f2c4e', '#141f3a'], sun: '#f3ecd2', window: '#ffc95c', wall: '#33436f', roof: '#0e172c', ink: '#f2f4fb' },
    dawn: { sky: ['#53689f', '#d99a9d', '#fbd3a4'], hills: ['#a27f97', '#6c6386', '#3d4566'], sun: '#ffe9b8', window: '#ffd98a', wall: '#f3dfd3', roof: '#8d4350', ink: '#ffffff' },
    day: { sky: ['#5fa8d6', '#a5d3e8', '#e4f1ec'], hills: ['#9cc5ae', '#5f9d80', '#2f7059'], sun: '#fff3c0', window: '#35566b', wall: '#fbf7ec', roof: '#c4573c', ink: '#0f2c3d' },
    dusk: { sky: ['#2c2f66', '#a4517c', '#f39a63'], hills: ['#7d416f', '#4d3160', '#2a2146'], sun: '#ffd27a', window: '#ffd06b', wall: '#6d4672', roof: '#1f1838', ink: '#ffffff' },
  }
  export type Light = keyof typeof LIGHT

  export function lightAt(hour: number): Light {
    if (hour < 6 || hour >= 21) return 'night'
    if (hour < 9) return 'dawn'
    return hour < 17 ? 'day' : 'dusk'
  }
  export const inkOf = (light: Light) => LIGHT[light].ink
  export const groundOf = (light: Light) => LIGHT[light].hills[2]
</script>

<script lang="ts">
  let { hour }: { hour: number } = $props()

  const light = $derived(lightAt(hour))
  const { sky, hills, sun, window, wall, roof } = $derived(LIGHT[light])
  // The sun passes from 6 to 21, and the moon in between.
  const progress = $derived(light === 'night' ? ((hour + 3) % 24) / 9 : (hour - 6) / 15)
  const x = $derived(200 + progress * 1200)
  const y = $derived(560 - Math.sin(progress * Math.PI) * 210)
  const stars = [[140, 90, 2], [300, 210, 1.5], [420, 70, 2.5], [560, 160, 1.5], [690, 60, 2], [830, 190, 2], [960, 90, 1.5], [1090, 230, 2.5], [1210, 70, 2], [1330, 170, 1.5], [1470, 100, 2.5], [1540, 260, 1.5], [220, 330, 1.5], [1010, 330, 1.5], [620, 300, 1.5]]
</script>

<svg viewBox="0 0 1600 900" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color={sky[0]} /><stop offset="0.45" stop-color={sky[1]} /><stop offset="0.8" stop-color={sky[2]} />
    </linearGradient>
  </defs>
  <rect width="1600" height="900" fill="url(#sky)" />
  {#if light === 'night'}{#each stars as [x, y, r]}<circle cx={x} cy={y} {r} fill="#fff" opacity="0.8" />{/each}{/if}
  <g class="sun">
    <circle cx={x} cy={y} r="120" fill={sun} opacity="0.14" />
    <circle cx={x} cy={y} r="82" fill={sun} opacity="0.18" />
    <circle cx={x} cy={y} r="52" fill={sun} />
  </g>
  <path fill={hills[0]} d="M0 610C180 540 330 520 520 590s330 60 520-20 380-60 560 20V900H0Z" />
  <path fill={hills[1]} d="M0 720C220 640 420 640 640 700s420 50 600-20 260-50 360-20V900H0Z" />
  <g transform="translate(600 604)">
    <path fill={wall} d="M0 34h92v56H0z" />
    <path fill={roof} d="M64 -8h13v32H64zM-13 38L46 -12l59 50z" />
    <path fill={window} d="M16 48h20v20H16zM58 48h18v42H58z" />
  </g>
  <path fill={hills[2]} d="M0 810C260 740 520 790 800 800s560-80 800-60V900H0Z" />
  <g fill={hills[2]}>
    <path d="M730 668l36 136h-72zM800 706l26 96h-52zM214 660l36 124h-72zM286 700l26 90h-52z" />
  </g>
</svg>

<style>
  svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  /* On phones, only the part above the form. */
  @media (max-width: 860px) { svg { height: 350px; } }
  .sun { animation: rise 1.4s cubic-bezier(0.2, 0.7, 0.2, 1); }
  @keyframes rise { from { transform: translateY(110px); opacity: 0; } }
</style>
