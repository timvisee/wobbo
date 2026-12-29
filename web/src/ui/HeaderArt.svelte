<script lang="ts" module>
  const LEAVES = [[150, 78, 0], [250, 108, 1], [352, 66, 2], [452, 120, 0], [560, 84, 1], [655, 62, 2], [748, 112, 1], [845, 88, 0], [945, 126, 2], [1050, 74, 1], [1148, 104, 0], [1252, 68, 2], [1350, 118, 1], [1450, 82, 0]]
  // Where buildings stand, how wide and how high.
  const BUILDINGS = [[40, 90, 74], [140, 66, 112], [215, 104, 60], [330, 72, 132], [412, 92, 88], [515, 58, 118], [584, 110, 70], [704, 74, 142], [788, 96, 96], [896, 60, 126], [966, 118, 66], [1094, 70, 116], [1174, 88, 82], [1272, 64, 136], [1346, 102, 72], [1458, 80, 106]]
  const FAR = [[0, 120, 104], [130, 90, 138], [262, 110, 92], [390, 84, 158], [486, 130, 110], [640, 90, 150], [752, 120, 118], [880, 96, 160], [1000, 120, 100], [1130, 88, 146], [1232, 120, 112], [1366, 90, 154], [1470, 130, 96]]
  const STARS = [[90, 60, 2], [170, 128, 1.500], [255, 40, 2.500], [330, 96, 1.500], [420, 30, 2], [470, 150, 2], [560, 62, 1.500], [640, 118, 2], [700, 36, 1.500], [905, 44, 2], [950, 140, 1.500], [1090, 30, 1.500], [1135, 156, 2], [1240, 104, 1.500], [1310, 42, 2.500], [1390, 132, 2], [1470, 66, 1.500], [1545, 110, 2]]
  const PATTERNS = [[[205, 88], [268, 58], [338, 74], [396, 44], [452, 80], [398, 110], [338, 74]], [[1002, 60], [1058, 92], [1122, 78], [1176, 112], [1238, 70]]]
  // Paper that comes down: where, how far turned, and which kind.
  const CONFETTI = Array.from({ length: 76 }, (_, i) => [(i * 137.500 + 23) % 1600, (i * 61.800 + (i % 7) * 9) % 188, (i * 47) % 180, i % 5])
</script>

<script lang="ts">
  // Drawings for the top of a project, made of shades of one color. Decoration,
  // so without a description. The middle and the bottom are always in view.
  import type { Drawing } from '../lib/looks'

  let { name, color }: { name: Drawing; color: string } = $props()
</script>

<svg viewBox="0 0 1600 200" preserveAspectRatio="xMidYMax slice" aria-hidden="true" style:--c={color}>
  <rect class="sky" width="1600" height="200" />
  {#if name === 'hills'}
    <circle class="glow" cx="905" cy="62" r="50" opacity="0.35" /><circle class="glow" cx="905" cy="62" r="31" />
    <path class="far" d="M0 122C180 84 330 82 520 112s330 34 560-6 340-22 520 4V200H0Z" />
    <g transform="translate(704 128)">
      <path class="near" d="M12 -46h8v22h-8z" /><path class="paper" d="M-24 -26H24V14H-24z" /><path class="near" d="M-33 -23L0 -51L33 -23z" />
      <path class="mid" d="M-16 -16h9v9h-9zM6 -16h11V14H6z" />
    </g>
    <path class="mid" d="M0 160C200 128 420 122 620 134s380 40 620 14 260-22 360-12V200H0Z" />
    <path class="near" d="M0 184C260 158 520 166 780 180s560-6 820-16V200H0Z" />
    {#each [[430, 172, 1], [462, 172, 0.7], [1010, 180, 0.9], [1190, 176, 1.100], [1226, 176, 0.7], [180, 176, 0.9]] as [x, y, size]}
      <path class="near" transform="translate({x} {y}) scale({size})" d="M0 -58L12 -32H7L18 4H-18L-7 -32H-12Z" />
    {/each}
  {:else if name === 'waves'}
    <circle class="glow" cx="690" cy="104" r="52" opacity="0.35" /><circle class="glow" cx="690" cy="104" r="34" />
    <path class="far" d="M0 118q50 -18 100 0t100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0 100 0V200H0Z" />
    <g transform="translate(908 128) rotate(-3)">
      <path class="paper" d="M4 -66V-8H46ZM-4 -56V-8H-32Z" /><path class="near" d="M-44 -2H54L38 18H-28Z" />
    </g>
    <path class="mid" d="M-60 146q65 -22 130 0t130 0 130 0 130 0 130 0 130 0 130 0 130 0 130 0 130 0 130 0 130 0 130 0V200H-60Z" />
    <path class="near" d="M-20 174q80 -20 160 0t160 0 160 0 160 0 160 0 160 0 160 0 160 0 160 0 160 0V200H-20Z" />
  {:else if name === 'garden'}
    <path class="far" d="M0 150C300 116 560 132 820 144s520 0 780-18V200H0Z" />
    {#each LEAVES as [x, height, kind], i}
      <g transform="translate({x} 184)">
        <path class="stem" d="M0 0V{-height}" />
        <path class="mid" d="M0 -16C-26 -16 -32 -34 -33 -44C-12 -44 0 -34 0 -16ZM0 -30C22 -30 28 -44 29 -54C10 -54 0 -46 0 -30Z" />
        <g transform="translate(0 {-height})">
          {#if kind === 0}
            {#each [0, 72, 144, 216, 288] as turn}<circle class={i % 2 ? 'paper' : 'near'} cx="0" cy="-12" r="9.500" transform="rotate({turn})" />{/each}<circle class="glow" r="7.500" />
          {:else if kind === 1}
            <path class="near" d="M-15 -22L-7 -14L0 -26L7 -14L15 -22V-4C15 6 8 11 0 11S-15 6 -15 -4Z" />
          {:else}
            {#each [-60, -30, 0, 30, 60] as turn}<path class="paper" d="M0 0C-6 -9 -5 -18 0 -24C5 -18 6 -9 0 0Z" transform="rotate({turn})" />{/each}<circle class="near" r="6" />
          {/if}
        </g>
      </g>
    {/each}
    <path class="near" d="M0 184C260 172 620 178 860 182s500 0 740-8V200H0Z" />
  {:else if name === 'kitchen'}
    <path class="far" d="M0 0H1600V26H0Z" opacity="0.5" />
    <path class="stem" d="M250 46H640M960 46H1350" />
    <g class="near">
      <path d="M300 46h5v44h-5zM289 88h27v30c0 9-6 14-13.500 14S289 127 289 118z" />
      <path d="M380 46h5v36h-5zM366 82h33l-4 42h-25z" />
      <path d="M462 46h5v40h-5zM464.500 84c15 0 20 13 20 26s-8 24-20 24-20-11-20-24 5-26 20-26z" />
      <path d="M1050 46h5v30h-5zM1052.500 76a28 28 0 1 1 0 56a28 28 0 1 1 0-56z" />
      <path d="M1130 46h5v30h-5zM1132.500 76a24 24 0 1 1 0 48a24 24 0 1 1 0-48z" />
      <path d="M1202 46h5v54h-5zM1196 98h17v36h-17z" />
    </g>
    <path class="mid" d="M548 46h4v28h-4zM528 74h44v10h-44zM532 84h36l-4 40h-28zM1276 46h4v34h-4zM1258 80h40v8h-40zM1262 88h32v38h-32z" />
    <g transform="translate(800 184)">
      <path class="near" d="M-66 -64H66V-10C66 -3 61 0 54 0H-54C-61 0 -66 -3 -66 -10ZM-84 -54h18v10h-18zM66 -54h18v10H66z" />
      <path class="mid" d="M-72 -76H72V-64H-72ZM-12 -88h24v12h-24z" />
      <path class="steam" d="M-26 -98c-9-12 9-18 0-32M0 -102c-9-12 9-18 0-32M26 -98c-9-12 9-18 0-32" />
    </g>
    <path class="paper" d="M610 150h70v28c0 4-3 6-7 6h-56c-4 0-7-2-7-6zM680 156h8c16 0 16 20 0 20h-8v-6h7c7 0 7-8 0-8h-7z" />
    <path class="mid" d="M930 126h44v58h-44zM936 116h32v10h-32zM990 140h36v44h-36zM995 131h26v9h-26z" />
    <path class="near" d="M0 184H1600V200H0Z" />
  {:else if name === 'city'}
    <circle class="glow" cx="700" cy="64" r="44" opacity="0.35" /><circle class="glow" cx="700" cy="64" r="28" />
    {#each FAR as [x, width, height]}<rect class="far" {x} y={200 - height} {width} {height} />{/each}
    {#each BUILDINGS as [x, width, height], i}
      <g class={i % 2 ? 'mid' : 'near'}>
        <rect {x} y={200 - height} {width} {height} rx="2" />
        {#if i % 4 === 1}<path d="M{x + width / 2 - 1.500} {200 - height - 22}h3v24h-3z" />{:else if i % 4 === 2}<path d="M{x} {201 - height}L{x + width / 2} {200 - height - 18}L{x + width} {201 - height}Z" />{/if}
      </g>
      {#each { length: Math.floor((height - 26) / 20) } as _, row}
        {#each { length: Math.floor((width - 14) / 20) } as _, column}
          {#if (i * 7 + row * 5 + column * 3) % 4}<rect class={(i + row * 3 + column) % 5 ? 'pane' : 'glow'} x={x + 12 + column * 20} y={200 - height + 14 + row * 20} width="9" height="11" rx="1" />{/if}
        {/each}
      {/each}
    {/each}
  {:else if name === 'paper'}
    {#each [[210, 168, -11, 0], [470, 178, 7, 1], [1180, 180, -8, 1], [1420, 166, 10, 0], [800, 174, -3, 2]] as [x, y, turn, kind]}
      <g transform="translate({x} {y}) rotate({turn})">
        <path class="shade" d="M-112 -120H118V110H-112z" />
        <path class={kind === 1 ? 'far' : 'paper'} d="M-116 -126H114V104H-116z" />
        {#if kind === 1}
          <path class="line" d="M-92 -88H90M-92 -62H90M-92 -36H40M-92 -10H70" />
        {:else}
          {#each [-90, -60, -30, 0] as top, i}
            <rect class="box" x="-94" y={top} width="15" height="15" rx="4" />
            {#if i < (kind ? 2 : 1)}<path class="tick" d="M-91 {top + 8}l4 4 7-8" />{/if}
            <path class="line" d="M-66 {top + 8}H{[74, 34, 88, 50][i]}" />
          {/each}
        {/if}
      </g>
    {/each}
    <g transform="translate(1000 128) rotate(38)">
      <path class="near" d="M-9 -96H9V48H-9z" /><path class="mid" d="M-9 -110H9V-96H-9z" /><path class="paper" d="M-9 48H9L0 76Z" /><path class="near" d="M-3.500 65H3.500L0 76Z" />
    </g>
  {:else if name === 'stars'}
    <rect class="near" width="1600" height="200" />
    <path class="mid" d="M0 0H1600V60C1200 130 900 20 560 96S160 120 0 70Z" opacity="0.4" />
    <path class="glow" d="M806 34a40 40 0 1 0 34 62a34 34 0 0 1 -34 -62z" />
    {#each PATTERNS as points}
      <path class="thread" d="M{points.map((point) => point.join(' ')).join('L')}" />
      {#each points as [x, y]}<circle class="glow" cx={x} cy={y} r="4" />{/each}
    {/each}
    {#each STARS as [x, y, r]}<circle class="paper" cx={x} cy={y} {r} opacity="0.75" />{/each}
    {#each [[560, 128, 1], [1290, 150, 0.8], [110, 150, 0.7], [1440, 38, 0.8]] as [x, y, size]}<path class="glow" transform="translate({x} {y}) scale({size})" d="M0 -13C1.500 -3 3 -1.500 13 0C3 1.500 1.500 3 0 13C-1.500 3 -3 1.500 -13 0C-3 -1.500 -1.500 -3 0 -13Z" />{/each}
  {:else}
    {#each CONFETTI as [x, y, turn, kind], i}
      <g transform="translate({x} {y}) rotate({turn})" class={['near', 'mid', 'far', 'paper', 'glow'][(i * 3) % 5]}>
        {#if kind === 0}<circle r="6" />{:else if kind === 1}<path d="M0 -8L8 6H-8Z" />{:else if kind === 4}<path class="curl" d="M-16 0q5 -10 10 0t10 0 10 0" />{:else}<rect x="-4.500" y="-9" width="9" height="18" rx="1.500" />{/if}
      </g>
    {/each}
  {/if}
</svg>

<style>
  svg {
    width: 100%; height: 100%;
    --near: light-dark(color-mix(in oklab, var(--c) 82%, #1d2b29), color-mix(in oklab, var(--c) 80%, #12161a));
    --mid: light-dark(color-mix(in oklab, var(--c) 68%, white), color-mix(in oklab, var(--c) 57%, #12161a));
    --far: light-dark(color-mix(in oklab, var(--c) 38%, white), color-mix(in oklab, var(--c) 38%, #12161a));
    --sky: light-dark(color-mix(in oklab, var(--c) 18%, white), color-mix(in oklab, var(--c) 22%, #12161a));
    --paper: light-dark(#fffdf8, color-mix(in oklab, var(--c) 22%, #cfd0cb));
    --glow: light-dark(#ffe9a8, #f0dc9f);
  }
  .sky { fill: var(--sky); }
  .far { fill: var(--far); }
  .mid { fill: var(--mid); }
  .near { fill: var(--near); }
  .paper { fill: var(--paper); }
  .glow { fill: var(--glow); }
  .pane { fill: var(--sky); opacity: 0.55; }
  .shade { fill: var(--near); opacity: 0.16; }
  .box { fill: none; stroke: var(--mid); stroke-width: 3; }
  .stem, .line, .tick, .steam, .thread { fill: none; stroke: var(--near); stroke-width: 4; stroke-linecap: round; stroke-linejoin: round; }
  .line { stroke: var(--mid); stroke-width: 5; opacity: 0.6; }
  .tick { stroke-width: 3.500; }
  .steam { stroke: var(--far); }
  .thread { stroke: var(--mid); stroke-width: 1.500; opacity: 0.8; }
  .curl { fill: none; stroke: currentColor; stroke-width: 4; stroke-linecap: round; color: var(--near); }
</style>
