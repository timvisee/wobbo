<script lang="ts">
  import Modal from './Modal.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const keys = [
    ['q', 'Add a task'], ['/ or Ctrl K', 'Search and jump to'], ['g then i', 'Go to inbox'], ['g then t', 'Go to today'],
    ['g then u', 'Go to upcoming'], ['g then p', 'Plan my day'], ['g then s', 'Go to settings'], ['m', 'Show or hide the sidebar'],
    ['Esc', 'Close'], ['?', 'Show this help'],
  ]
  const taskKeys = [
    ['↑ ↓ or j k', 'Go to a task'], ['Enter', 'Open it'], ['e', 'Complete it'], ['d', 'Change the date'], ['1 to 4', 'Set the priority'], ['Delete', 'Delete it'], ['Alt ↑ ↓', 'Move it up or down'],
    ['Ctrl click', 'Select several'], ['Shift click, Shift ↑ ↓', 'Select a range'], ['Esc', 'Clear the selection'],
  ]
  const examples = [
    ['tomorrow 17:00, next friday, 5 jan, in 2 weeks', 'Date and time'],
    ['every day, every 2 weeks on mon, every last day', 'Repeat'],
    ['every! 3 days', 'Repeat, counting from when you complete it'],
    ['every ~2 weeks, about every month', 'Repeat roughly, never overdue'],
    ['wait until monday', 'Hide it until then'],
    ['#project /section', 'Where it goes'], ['@label', 'Label'], ['+name', 'Assign'], ['p1, p2, p3', 'Priority'],
  ]
</script>

<Modal title="Tips and shortcuts" {onclose} width={540}>
  <div class="help">
    <h3>Type these when adding a task</h3>
    <dl>{#each examples as [text, meaning]}<dt><code>{text}</code></dt><dd>{meaning}</dd>{/each}</dl>
    <p class="small muted">Recognized words light up. Click on one to keep it as plain text.</p>
    <p class="small muted">Paste a list to add every line as a task. Right-click a task for more actions.</p>
    <h3>Tasks on screen</h3>
    <dl>{#each taskKeys as [key, meaning]}<dt><kbd>{key}</kbd></dt><dd>{meaning}</dd>{/each}</dl>
    <p class="small muted">With several tasks selected, these keys apply to the entire selection.</p>
    <h3>Everywhere</h3>
    <dl>{#each keys as [key, meaning]}<dt><kbd>{key}</kbd></dt><dd>{meaning}</dd>{/each}</dl>
  </div>
</Modal>

<style>
  .help { padding: 8px 18px 20px; display: grid; gap: 10px; }
  h3 { font-size: 14px; margin-top: 6px; }
  dl { display: grid; grid-template-columns: 1.4fr 1fr; gap: 6px 14px; margin: 0; font-size: 14px; }
  dd { margin: 0; color: var(--muted); }
  code, kbd { font: 13px ui-monospace, monospace; background: var(--bg-hover); border-radius: 4px; padding: 1px 5px; }
</style>
