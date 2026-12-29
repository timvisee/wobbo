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
</script>

<svg class="mascot {mood}" viewBox="0 0 120 120" width={size} height={size} aria-hidden="true" fill="none" stroke-linecap="round" stroke-linejoin="round">
  <ellipse class="shadow" cx="60" cy="106" rx="27" ry="4" fill="#3A1420" opacity="0.13" />
  <g class="body">
    <g stroke="#EC6250" stroke-width="8">
      {#if mood === 'happy'}<path d="M28 60Q15 53 13 38" /><path d="M92 60q13-7 15-22" />
      {:else}
        <path d="M27 70q-11 4-13 14" />
        {#if mood === 'hello'}<path class="wave" d="M92 64q13-5 16-20" />
        {:else if mood === 'puzzled'}<path d="M92 72q15 2 15-13" />
        {:else}<path d="M93 70q11 4 13 14" />{/if}
      {/if}
    </g>
    <path d="M60 22C85 22 97 32 98 59C99 89 84 105 60 105C36 105 21 89 22 59C23 32 35 22 60 22Z" fill="#FF7E67" />
    <path d="M22.3 70C25 93 39 105 60 105S95 93 97.7 70C92 88 78 96 60 96S28 88 22.3 70Z" fill="#EC6250" opacity="0.55" />
    <g fill="#F4543F" opacity="0.35"><ellipse cx="35" cy="71" rx="5.5" ry="3.8" /><ellipse cx="85" cy="71" rx="5.5" ry="3.8" /></g>
    <g stroke="#3A1420" stroke-width="6.2">
      {#if mood === 'sleepy'}
        <path d="M39 57q6 5 12 0M69 57q6 5 12 0" stroke-width="5" /><path d="M55 77q5 3 10 0" stroke-width="5" />
      {:else if mood === 'puzzled'}
        <path d="M73 43q6-5 12-1" stroke-width="4.5" /><path d="M50 79q5-6 10-1t10-2" stroke-width="5" />
      {:else if mood === 'happy'}
        <path d="M64 56l5.6 5.6L81 49" /><path d="M44 71h32c0 12-7 18-16 18s-16-6-16-18Z" fill="#3A1420" stroke-width="4" /><path d="M54 85q6-5 12 0" stroke="#FF7E67" stroke-width="5" />
      {:else}
        {#if mood !== 'working'}<path d="M64 56l5.6 5.6L81 49" />{/if}<path d="M43 74c8 12 26 12 34 0" />
      {/if}
    </g>
    {#if mood !== 'sleepy'}<circle class="eye" cx="46" cy="56" r="5.6" fill="#3A1420" />{/if}
    {#if mood === 'puzzled' || mood === 'working'}<circle class="eye" cx="76" cy="56" r="5.6" fill="#3A1420" />{/if}
    {#if mood === 'working'}
      <path d="M29 37C31 19 43 12 60 12s29 7 31 25Z" fill="#FFC94D" /><path d="M23 38h74" stroke="#F0A92E" stroke-width="7" /><path d="M60 13v17" stroke="#F0A92E" stroke-width="7" />
    {/if}
  </g>
  {#if mood === 'happy'}
    <g class="bits" stroke-width="5"><path d="M27 17l3 5" stroke="#FFC94D" /><path d="M60 5v5" stroke="#4FB286" /><path d="M93 17l-3 5" stroke="#6C8CF5" /><path d="M8 24h.1M112 24h.1" stroke="#FF7E67" /></g>
  {:else if mood === 'sleepy'}
    <g class="bits" stroke="#8E9BB3"><path d="M95 27h8l-8 9h8" stroke-width="3.5" /><path d="M108 10h6l-6 7h6" stroke-width="3" /></g>
  {:else if mood === 'puzzled'}
    <g class="bits" stroke="#8E9BB3" stroke-width="4.5"><path d="M101 17c0-9 13-9 13 0c0 6-6 5-6 11M108 36h.1" /></g>
  {/if}
</svg>

<style>
  .mascot { flex: none; overflow: visible; }
  .body { transform-origin: 60px 104px; animation: wobble 1.3s 0.15s ease-out both; }
  .sleepy .body { rotate: -7deg; animation: breathe 4s ease-in-out infinite; }
  .wave { transform-origin: 92px 64px; animation: wave 0.45s 0.5s ease-in-out 4 alternate; }
  .eye { transform-box: fill-box; transform-origin: center; animation: blink 5s 2s infinite; }
  .happy .body { animation: hop 0.8s 0.1s ease-out both; }
  .happy .bits { transform-origin: 60px 60px; animation: burst 0.5s 0.35s ease-out both; }
  .mascot:hover .body { animation: again 1.3s ease-out; }
  @keyframes wobble { 0% { transform: rotate(0); } 18% { transform: rotate(-11deg); } 40% { transform: rotate(8deg); } 60% { transform: rotate(-5deg); } 80% { transform: rotate(2deg); } }
  @keyframes again { 18% { transform: rotate(11deg); } 40% { transform: rotate(-8deg); } 60% { transform: rotate(5deg); } 80% { transform: rotate(-2deg); } }
  @keyframes breathe { 50% { transform: scale(1.02, 0.975); } }
  @keyframes wave { to { transform: rotate(-20deg); } }
  @keyframes blink { 0%, 95%, 100% { transform: none; } 97.5% { transform: scaleY(0.1); } }
  @keyframes hop { 25% { transform: scale(1.06, 0.92); } 50% { transform: translateY(-9px) scale(0.97, 1.04); } 75% { transform: scale(1.04, 0.96); } }
  @keyframes burst { from { transform: scale(0.6); opacity: 0; } }
</style>
