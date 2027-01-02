<script lang="ts">
  import { lettersWork } from '../lib/shortcuts.svelte'
  import { uses } from '../lib/settings.svelte'
  import { showHeading } from '../lib/tabs'
  import Modal from './Modal.svelte'

  let { onclose }: { onclose: () => void } = $props()

  /** Without the keys that are turned off. */
  const on = lettersWork()
  const pick = (keys: (string[] | false)[]) => keys.filter((key) => !!key)
  const keys = pick([
    on && ['q', 'Add a task'], [on ? '/ or Ctrl K' : 'Ctrl K', 'Search and jump to'], on && ['g then i', 'Go to inbox'], on && ['g then t', 'Go to today'],
    on && ['g then u', 'Go to upcoming'], on && uses('plan') && ['g then p', 'Plan my day'], on && ['g then n', 'See notifications'], on && ['g then s', 'Go to settings'], on && ['m', 'Show or hide the sidebar'],
    [on ? 'z or Ctrl Z' : 'Ctrl Z', 'Undo what you just did'], ['Esc', 'Close'], on && ['?', 'Show this help'],
  ])
  const taskKeys = pick([
    [on ? '↑ ↓ or j k' : '↑ ↓', 'Go to a task'], ['Enter', 'Open it'], on && ['e or x', 'Complete it'], on && ['d', 'Change the date'], on && ['1 to 4', 'Set the priority'], ['Delete', 'Delete it'], ['Alt ↑ ↓', 'Move it up or down'],
    ['Menu key', 'More actions'], ['Ctrl Space', 'While typing, make a recognized word plain text'],
    [on ? 's or Ctrl click' : 'Ctrl click', 'Select several'], ['Shift click, Shift ↑ ↓', 'Select a range'], ['Ctrl A', 'Then select all'], ['Esc', 'Clear the selection'],
  ])
  const touches = [
    ['Tap the circle', 'Complete a task'], ['Tap its name', 'See and change everything about it'], ['⋯ in an open task', 'More, such as selecting several'],
    ['Swipe to the right', 'Complete it'], ['Swipe to the left', 'Pick a date'], ['Hold and drag', 'Move it'], ['Browse', 'Projects, labels and settings'],
  ]
  const examples = pick([
    ['tomorrow 17:00, next friday, 5 jan, in 2 weeks', 'Date and time'],
    ['every day, every 2 weeks on mon, every last day', 'Repeat'],
    ['every! 3 days', 'Repeat, counting from when you complete it'],
    uses('chores') && ['every ~2 weeks, about every month', 'Repeat roughly, never overdue'],
    uses('waiting') && ['wait until monday, wait until &task', 'Hide it until then'],
    ['&task', 'Mention another task'],
    ['#project /section', 'Where it goes'], ['@label', 'Label'], ['+name', 'Assign'], ['p1, p2, p3', 'Priority'],
  ])
  const styles = [
    ['**bold**, *italic*, ~~gone~~', 'Bold, italic and crossed out'], ['- item, 1. item', 'A list'], ['- [ ] item', 'A box to check off'],
    ['# title, > quote, `code`', 'Titles, quotes and code'], ['[name](https://…)', 'A link with a name'],
  ]
</script>

<Modal title="Tips and shortcuts" {onclose} width={540}>
  <div class="help">
    <div class="touch">
      <h3>With your fingers</h3>
      <dl>{#each touches as [what, meaning]}<dt>{what}</dt><dd>{meaning}</dd>{/each}</dl>
      <p class="small muted">Choose “Add to home screen” in the menu of your browser to open it like an app.</p>
    </div>
    <h3>Type these when adding a task</h3>
    <dl>{#each examples as [text, meaning]}<dt><code>{text}</code></dt><dd>{meaning}</dd>{/each}</dl>
    <p class="small muted">Recognized words light up. Click on one to keep it as plain text.</p>
    <p class="small muted">Paste a list to add every line as a task.{' '}<span class="mouse">Right-click a task for more actions.</span></p>
    <h3>In descriptions and comments</h3>
    <dl>{#each styles as [text, meaning]}<dt><code>{text}</code></dt><dd>{meaning}</dd>{/each}</dl>
    <p class="small muted mouse">Ctrl B and Ctrl I do that too. Paste an address over a few words to make those a link.</p>
    <div class="mouse">
      <h3>Tasks on screen</h3>
      <dl>{#each taskKeys as [key, meaning]}<dt><kbd>{key}</kbd></dt><dd>{meaning}</dd>{/each}</dl>
      <p class="small muted">With several tasks selected, these keys apply to the entire selection.</p>
      {#if on}<p class="small muted">In an open task, j and k go to the next and previous one. The keys e, d and 1 to 4 work there too.</p>{/if}
      <h3>Everywhere</h3>
      <dl>{#each keys as [key, meaning]}<dt><kbd>{key}</kbd></dt><dd>{meaning}</dd>{/each}</dl>
      <p class="small muted">{on ? 'Do keys of a single letter get in your way?' : 'Keys of a single letter are turned off on this device.'} <a href="/settings" onclick={() => { onclose(); showHeading('Keyboard') }}>{on ? 'Turn them off' : 'Turn them on'}</a></p>
    </div>
    <p class="more small"><a href="https://github.com/timvisee/wobbo/blob/master/docs/features.md" target="_blank" rel="noreferrer">Everything it can do</a><a href="/settings/about" onclick={onclose}>About, and report a problem</a></p>
  </div>
</Modal>

<style>
  .help { padding: 8px 18px 20px; display: grid; gap: 10px; }
  .help > div { display: grid; gap: 10px; }
  .help > .touch { display: none; }
  @media (hover: none) { .help .mouse { display: none; } .help > .touch { display: grid; } }
  .more { display: flex; flex-wrap: wrap; gap: 6px 20px; margin-top: 8px; padding-top: 14px; border-top: 1px solid var(--line-soft); }
  .more a { color: var(--accent); font-weight: 600; }
  h3 { font-size: 14px; margin-top: 6px; }
  dl { display: grid; grid-template-columns: 1.4fr 1fr; gap: 6px 14px; margin: 0; font-size: 14px; }
  dd { margin: 0; color: var(--muted); }
  code, kbd { font: 13px ui-monospace, monospace; background: var(--bg-hover); border-radius: 4px; padding: 1px 5px; }
</style>
