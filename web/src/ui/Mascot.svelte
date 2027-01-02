<script lang="ts" module>
  export const MOODS = {
    hello: 'Says hello',
    calm: 'All is well',
    happy: 'You did it',
    puzzled: 'Can’t find it',
    sleepy: 'Offline',
    working: 'Maintenance',
  }
  export type Mood = keyof typeof MOODS
</script>

<script lang="ts">
  // Wobbo, who has the face of the app icon. Round at the bottom like a toy that
  // tips over, and always comes back up. See design/mascot for these as files.
  let { mood = 'calm', size = 112 }: { mood?: Mood; size?: number } = $props()

  /** How he holds the right one. All have the same kind of curve, or they can't move from one to the other. */
  const ARMS: Partial<Record<Mood, string>> = { happy: 'M92 60q13 -7 15 -22', hello: 'M92 64q13 -5 16 -20', puzzled: 'M92 72q15 2 15 -13' }
</script>

<!-- Every part is always there, so that one mood can turn into another. -->
<svg class="mascot {mood}" viewBox="0 0 120 120" width={size} height={size} aria-hidden="true" fill="none" stroke-linecap="round" stroke-linejoin="round">
  <ellipse class="shadow" cx="60" cy="106" rx="27" ry="4" fill="#43190F" opacity="0.13" />
  <!-- One for each thing that moves him, so that these never get in each other's way. -->
  <g class="pose"><g class="breath"><g class="body">
    <g stroke="#F27650" stroke-width="8">
      <path class="arm" d={mood === 'happy' ? 'M28 60q-13 -7 -15 -22' : 'M27 70q-11 4 -13 14'} /><g class="right-arm"><path class="arm" d={ARMS[mood] ?? 'M93 70q11 4 13 14'} /></g>
    </g>
    <path d="M60 22C85 22 97 32 98 59C99 89 84 105 60 105C36 105 21 89 22 59C23 32 35 22 60 22Z" fill="#FFA566" />
    <path d="M22.3 70C25 93 39 105 60 105S95 93 97.7 70C92 88 78 96 60 96S28 88 22.3 70Z" fill="#F27650" opacity="0.55" />
    <g fill="#EE4F5E" opacity="0.26"><ellipse cx="35" cy="71" rx="5.5" ry="3.8" /><ellipse cx="85" cy="71" rx="5.5" ry="3.8" /></g>
    <g stroke="#43190F" stroke-width="6.2">
      <path class={['part', { on: mood !== 'sleepy' && mood !== 'puzzled' && mood !== 'working' }]} d="M64 56l5.6 5.6L81 49" />
      <path class={['part', { on: mood === 'sleepy' }]} d="M39 57q6 5 12 0M69 57q6 5 12 0" stroke-width="5" />
      <path class={['part', { on: mood === 'puzzled' }]} d="M73 43q6-5 12-1" stroke-width="4.5" />
      <path class={['part mouth', { on: mood === 'hello' || mood === 'calm' || mood === 'working' }]} d="M43 74c8 12 26 12 34 0" />
      <path class={['part mouth', { on: mood === 'sleepy' }]} d="M55 77q5 3 10 0" stroke-width="5" />
      <path class={['part mouth', { on: mood === 'puzzled' }]} d="M50 79q5-6 10-1t10-2" stroke-width="5" />
      <g class={['part mouth', { on: mood === 'happy' }]}><path d="M44 71h32c0 12-7 18-16 18s-16-6-16-18Z" fill="#43190F" stroke-width="4" /><path d="M54 85q6-5 12 0" stroke="#FFA566" stroke-width="5" /></g>
    </g>
    <g class={['part lid', { on: mood !== 'sleepy' }]}><circle class="eye" cx="46" cy="56" r="5.6" fill="#43190F" /></g>
    <g class={['part lid', { on: mood === 'puzzled' || mood === 'working' }]}><circle class="eye" cx="76" cy="56" r="5.6" fill="#43190F" /></g>
    <g class={['part helmet', { on: mood === 'working' }]}>
      <path d="M29 37C31 19 43 12 60 12s29 7 31 25Z" fill="#FFC94D" /><path d="M23 38h74" stroke="#F0A92E" stroke-width="7" /><path d="M60 13v17" stroke="#F0A92E" stroke-width="7" />
    </g>
  </g></g></g>
  <g class={['part bits', { on: mood === 'happy' }]} stroke-width="5"><path d="M27 17l3 5" stroke="#FFC94D" /><path d="M60 5v5" stroke="#4FB286" /><path d="M93 17l-3 5" stroke="#6C8CF5" /><path d="M8 24h.1M112 24h.1" stroke="#FFA566" /></g>
  <g class={['part bits', { on: mood === 'sleepy' }]} stroke="#8E9BB3"><path d="M95 27h8l-8 9h8" stroke-width="3.5" /><path d="M108 10h6l-6 7h6" stroke-width="3" /></g>
  <g class={['part bits', { on: mood === 'puzzled' }]} stroke="#8E9BB3" stroke-width="4.5"><path d="M101 17c0-9 13-9 13 0c0 6-6 5-6 11M108 36h.1" /></g>
</svg>

<style>
  .mascot { flex: none; overflow: visible; }
  .pose, .breath, .body { transform-origin: 60px 104px; }
  .pose { transition: rotate 0.6s ease-in-out, scale 0.7s ease-in-out; }
  .sleepy .pose { rotate: -7deg; }
  .body { animation: wobble 1.7s ease-in-out both; }
  .sleepy .body { animation: none; }
  .sleepy .breath { animation: breathe 4s ease-in-out infinite; }
  .happy .body { animation: hop 0.95s 0.1s both; }
  /* Pushing him is a transition, so that letting go halfway doesn't make him jump. */
  @media (hover: hover) { .mascot:not(.sleepy):hover .pose { rotate: 5deg; transition: rotate 0.9s linear(0, 0.5 12%, 1.5 28%, 1.72 34%, 1.2 48%, 0.72 60%, 0.88 72%, 1.08 84%, 1); } }

  /* Safari can't do this, and changes it at once. */
  .arm { transition: d 0.45s ease-in-out; }
  .right-arm { transform-origin: 92px 64px; }
  /* Starts and ends at rest. */
  .hello .right-arm { animation: wave 2.1s 0.5s ease-in-out; }

  .part { opacity: 0; transition: opacity 0.25s ease-in-out, scale 0.35s ease-in-out, translate 0.45s ease-in-out; }
  .part.on { opacity: 1; }
  .mouth, .lid, .bits { transform-box: fill-box; transform-origin: center; scale: 0.7; }
  .lid { scale: 1 0.1; }
  .mouth.on, .lid.on, .bits.on { scale: 1; }
  .helmet { translate: 0 -16px; }
  .helmet.on { translate: 0; }
  .bits.on { animation: burst 0.5s 0.15s ease-out backwards; }
  .eye { transform-box: fill-box; transform-origin: center; animation: blink 5s 2s ease-in-out infinite; }

  @keyframes wobble { 0%, 100% { transform: rotate(0); } 15% { transform: rotate(-10deg); } 36% { transform: rotate(7deg); } 57% { transform: rotate(-4deg); } 78% { transform: rotate(1.6deg); } }
  @keyframes breathe { 50% { transform: scale(1.02, 0.975); } }
  @keyframes wave { 0%, 100% { transform: rotate(0); } 14%, 42%, 70% { transform: rotate(-20deg); } 28%, 56%, 84% { transform: rotate(3deg); } }
  @keyframes blink { 0%, 94%, 100% { transform: none; } 97% { transform: scaleY(0.1); } }
  /* Fast at the ground and slow at the top, like a real jump. */
  @keyframes hop {
    0%, 100% { transform: none; animation-timing-function: ease-in-out; }
    22% { transform: scale(1.06, 0.92); animation-timing-function: cubic-bezier(0.2, 0.7, 0.4, 1); }
    48% { transform: translateY(-9px) scale(0.98, 1.03); animation-timing-function: cubic-bezier(0.6, 0, 0.8, 0.3); }
    72% { transform: scale(1.04, 0.96); animation-timing-function: ease-in-out; }
  }
  @keyframes burst { from { scale: 0.6; opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .pose, .arm, .part { transition: none; } }
</style>
