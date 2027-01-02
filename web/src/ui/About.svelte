<script lang="ts">
  import { serverName, store } from '../lib/store.svelte'
  import Mascot, { MOODS, type Mood } from './Mascot.svelte'
  import Icon, { type IconName } from './Icon.svelte'

  const SOURCE = 'https://github.com/timvisee/wobbo'
  const LINKS: { href: string; icon: IconName; title: string; text: string }[] = [
    { href: SOURCE, icon: 'link', title: 'Wobbo on GitHub', text: 'The source code' },
    { href: `${SOURCE}/releases`, icon: 'sun', title: 'What’s new', text: 'What changed in each version' },
    { href: `${SOURCE}/blob/master/docs/features.md`, icon: 'list', title: 'Everything it can do', text: 'With tips, and what you can type' },
    { href: `${SOURCE}/tree/master/docs`, icon: 'settings', title: 'Documentation', text: 'About running a server, backups and the API' },
    { href: `${SOURCE}/issues`, icon: 'comment', title: 'Report a problem', text: 'Or suggest something' },
  ]
</script>

<div class="intro">
  <Mascot mood="hello" size={104} />
  <div>
    <h2>Wobbo</h2>
    {#if store.server.version}<p class="muted">Version {store.server.version}</p>{/if}
  </div>
</div>
<p>A calm todo app for yourself, your household or your team, that runs on a server of your own.{#if serverName() !== 'Wobbo'}{' '}This one is called {serverName()}.{/if}</p>
<ul>
  {#each LINKS as { href, icon, title, text } (href)}
    <li><a {href} target="_blank" rel="noreferrer"><Icon name={icon} /><span><strong>{title}</strong><span class="muted small">{text}</span></span></a></li>
  {/each}
</ul>
<section aria-labelledby="mascot">
  <h3 id="mascot">Meet Wobbo</h3>
  <p class="muted">The face of the app. Sometimes tips over, and always comes back up. You’ll run into each other here and there.</p>
  <ul class="moods">
    {#each Object.entries(MOODS) as [mood, name] (mood)}<li><Mascot mood={mood as Mood} size={84} /><span class="muted small">{name}</span></li>{/each}
  </ul>
</section>

<style>
  section { margin-top: 32px; }
  h3 { font-size: 17px; }
  .moods { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 18px 8px; border: 0; }
  .moods li { display: grid; justify-items: center; gap: 4px; }
  .intro { display: flex; align-items: center; gap: 16px; margin-bottom: 16px; }
  h2 { font-size: 22px; }
  ul { margin-top: 18px; border-top: 1px solid var(--line-soft); }
  a { display: flex; align-items: center; gap: 14px; min-height: 58px; padding: 9px 6px; border-bottom: 1px solid var(--line-soft); color: inherit; text-decoration: none; }
  a:hover { background: var(--bg-hover); }
  a :global(svg) { flex: none; color: var(--accent); }
  strong { display: block; font-weight: 500; }
</style>
