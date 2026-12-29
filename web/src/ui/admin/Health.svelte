<script lang="ts">
  // Whether the server is fine, at a glance.
  import type { Check } from '../../lib/health'
  import Icon from '../Icon.svelte'

  let { checks }: { checks: Check[] } = $props()
  const bad = $derived(checks.filter(({ level }) => level === 'bad').length)
  const notes = $derived(checks.filter(({ level }) => level === 'note').length)
  const LEVELS = { good: 'Fine', note: 'Good to know', bad: 'Needs attention' }
</script>

<section class={{ bad }} aria-labelledby="health">
  <header>
    <span class="mark"><Icon name={bad ? 'flag' : 'check'} size={20} /></span>
    <div>
      <h2 id="health">{bad ? `${bad} ${bad === 1 ? 'thing needs' : 'things need'} your attention` : 'Everything is fine'}</h2>
      {#if notes}<p class="small muted">And {notes} {notes === 1 ? 'thing' : 'things'} that may be good to know</p>{/if}
    </div>
  </header>
  <ul>
    {#each checks as { name, level, text, advice, link } (name)}
      <li class={level}>
        <span class="dot" role="img" aria-label={LEVELS[level]}></span>
        <strong>{name}</strong>
        <div class="what"><p>{text}</p>{#if advice}<p class="small muted">{advice}</p>{/if}</div>
        {#if link && level !== 'good'}<a href={link.path}>{link.title}</a>{/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  section { margin-bottom: 34px; border: 1px solid var(--line); border-radius: 14px; }
  header { display: flex; align-items: center; gap: 13px; padding: 14px 16px; }
  h2 { font-size: 17px; }
  .mark { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
  .bad .mark { background: color-mix(in srgb, var(--danger) 13%, transparent); color: var(--danger); }
  li { display: grid; grid-template-columns: 10px 118px 1fr auto; align-items: baseline; gap: 2px 12px; padding: 9px 16px; border-top: 1px solid var(--line-soft); font-size: 14.5px; line-height: 1.45; }
  strong { font-weight: 500; }
  .dot { background: var(--accent); }
  .note .dot { background: transparent; border: 2px solid var(--muted); }
  li.bad .dot { background: var(--danger); }
  .what { min-width: 0; overflow-wrap: anywhere; }
  .good .what { color: var(--muted); }
  a { color: var(--accent); font-weight: 600; white-space: nowrap; }
  a:hover { text-decoration: underline; }
  @media (max-width: 760px) {
    li { grid-template-columns: 10px 1fr auto; }
    .what { grid-column: 2 / -1; }
    li a { grid-row: 1; grid-column: 3; }
  }
</style>
