<script lang="ts" module>
  import type { Season } from '../lib/season'

  // Sky from top to bottom, hills from far to near, and what the sun looks like.
  const LIGHT = {
    night: { sky: ['#0d1730', '#22335c', '#43507d'], hills: ['#2c3a63', '#1f2c4e', '#141f3a'], sun: '#f3ecd2', window: '#ffc95c', wall: '#33436f', roof: '#0e172c', ink: '#f2f4fb' },
    dawn: { sky: ['#53689f', '#d99a9d', '#fbd3a4'], hills: ['#a27f97', '#6c6386', '#3d4566'], sun: '#ffe9b8', window: '#ffd98a', wall: '#f3dfd3', roof: '#8d4350', ink: '#ffffff' },
    day: { sky: ['#5fa8d6', '#a5d3e8', '#e4f1ec'], hills: ['#9cc5ae', '#5f9d80', '#2f7059'], sun: '#fff3c0', window: '#35566b', wall: '#fbf7ec', roof: '#c4573c', ink: '#0f2c3d' },
    dusk: { sky: ['#2c2f66', '#a4517c', '#f39a63'], hills: ['#7d416f', '#4d3160', '#2a2146'], sun: '#ffd27a', window: '#ffd06b', wall: '#6d4672', roof: '#1f1838', ink: '#ffffff' },
  }
  export type Light = keyof typeof LIGHT

  /** Other hills for a season, and trees that don't have their color. Without them, the hills are green. */
  const SEASONAL: Partial<Record<Season, Partial<Record<Light, { hills: string[]; trees?: string }>>>> = {
    winter: {
      night: { hills: ['#46578a', '#35446f', '#8393bd'], trees: '#1a2747' },
      dawn: { hills: ['#b995a8', '#a395b5', '#dcd3e2'], trees: '#4a4f74' },
      day: { hills: ['#e3eef2', '#c4dae3', '#f7fbfc'], trees: '#2f6a5b' },
      dusk: { hills: ['#a7789a', '#7d6190', '#b9a6c9'], trees: '#33285a' },
    },
    spring: { day: { hills: ['#b5d79f', '#7db57a', '#3b7f5a'] } },
    autumn: { day: { hills: ['#e0bd78', '#c08c4c', '#7d5a35'], trees: '#a84f2b' } },
  }

  export function lightAt(hour: number): Light {
    if (hour < 6 || hour >= 21) return 'night'
    if (hour < 9) return 'dawn'
    return hour < 17 ? 'day' : 'dusk'
  }
  export const inkOf = (light: Light) => LIGHT[light].ink
  export const groundOf = (light: Light, season?: Season) => ((season && SEASONAL[season]?.[light]) ?? LIGHT[light]).hills[2]
</script>

<script lang="ts">
  import { skyAtTop } from '../lib/touch'

  /** `high` is how far the sun climbs, for when there is less sky to show. */
  let { hour, high = 190, season }: { hour: number; high?: number; season?: Season } = $props()

  const light = $derived(lightAt(hour))
  const { sky, sun, window, wall, roof } = $derived(LIGHT[light])
  const seasonal = $derived(season && SEASONAL[season]?.[light])
  const hills = $derived(seasonal?.hills ?? LIGHT[light].hills)
  const snow = $derived(season === 'winter')
  // On white hills, a path of the sky's color can't be seen.
  const path = $derived(snow && light === 'day' ? '#7f9fae' : sky[2])
  // The sun passes from 6 to 21, and the moon in between. It stays clear of the
  // greeting above and the form on the right.
  const progress = $derived(light === 'night' ? ((hour + 3) % 24) / 9 : (hour - 6) / 15)
  const x = $derived(330 + progress * 400)
  const y = $derived(570 - Math.sin(progress * Math.PI) * high)
  /** Trees on the front hill: where they stand, and their size. */
  const trees = [[150, 806, 1], [212, 800, 0.68], [668, 815, 0.95], [728, 818, 0.64], [1180, 806, 0.8]]
  const stars = [[140, 90, 2], [300, 210, 1.5], [420, 70, 2.5], [560, 160, 1.5], [690, 60, 2], [830, 190, 2], [960, 90, 1.5], [1090, 230, 2.5], [1210, 70, 2], [1330, 170, 1.5], [1470, 100, 2.5], [1540, 260, 1.5], [220, 330, 1.5], [1010, 330, 1.5], [620, 300, 1.5]]
</script>

<svg viewBox="0 0 1600 900" preserveAspectRatio="xMinYMax slice" aria-hidden="true" {@attach skyAtTop(sky[0])}>
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color={sky[0]} /><stop offset="0.45" stop-color={sky[1]} /><stop offset="0.8" stop-color={sky[2]} />
    </linearGradient>
  </defs>
  <!-- Ends behind the front hill, or a line of it shows below that. -->
  <rect width="1600" height="870" fill="url(#sky)" />
  {#if light === 'night'}{#each stars as [x, y, r]}<circle cx={x} cy={y} {r} fill="#fff" opacity="0.8" />{/each}{/if}
  <g class="sun">
    <circle cx={x} cy={y} r="104" fill={sun} opacity="0.14" />
    <circle cx={x} cy={y} r="74" fill={sun} opacity="0.18" />
    <circle cx={x} cy={y} r="47" fill={sun} />
  </g>
  <path fill={hills[0]} d="M0 640C160 590 300 560 470 590s330 70 540 4 390-64 590 6V870H0Z" />
  <!-- The house stands on top of the hill, which is drawn over its foot. -->
  <g transform="translate(430 664)">
    <g class="smoke" fill={sky[2]}><circle cx="36" cy="-128" r="7" /><circle cx="45" cy="-148" r="10" /><circle cx="60" cy="-172" r="13" /></g>
    <path fill={roof} d="M28 -112h15v44H28z" />
    <path fill={wall} d="M-50 -60H50V14H-50z" />
    <path fill={roof} d="M-66 -54L0 -108L66 -54z" />
    {#if snow}<path class="snow" d="M-66 -54L0 -108L66 -54L52 -54L34 -62L18 -52L0 -64L-16 -54L-34 -64L-48 -54Z" />{/if}
    <path fill={window} d="M-33 -40h11v11h-11zM-20 -40h11v11h-11zM-33 -27h11v11h-11zM-20 -27h11v11h-11zM12 -40h22V14H12z" />
  </g>
  <path fill={hills[1]} d="M0 738C130 700 280 662 430 662S740 744 960 726s420-86 640-34V870H0Z" />
  <path fill={path} opacity="0.3" d="M443 662C470 700 408 728 446 800H500C452 736 508 704 463 663Z" />
  <path fill={hills[2]} d="M0 820C220 770 420 782 640 808S1160 812 1600 758V900H0Z" />
  <g fill={seasonal?.trees ?? hills[2]}>
    {#each trees as [x, y, size]}
      <g transform="translate({x} {y}) scale({size})">
        <path d="M0 -138L27 -76H15L40 6H-40L-15 -76H-27Z" />
        {#if snow}<path class="snow" d="M0 -138L19 -94L9 -100L0 -92L-9 -100L-19 -94Z" />{/if}
      </g>
    {/each}
  </g>
</svg>

<style>
  svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  .sun { animation: rise 1.4s cubic-bezier(0.2, 0.7, 0.2, 1); }
  .smoke { opacity: 0.45; }
  .snow { fill: #fff; opacity: 0.92; }
  @keyframes rise { from { transform: translateY(110px); opacity: 0; } }
</style>
