<script lang="ts">
  import Modal from './Modal.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const keys = [
    ['q', 'Add a task'], ['/ or Ctrl K', 'Search and jump to'], ['g then i', 'Go to inbox'], ['g then t', 'Go to today'],
    ['g then u', 'Go to upcoming'], ['Esc', 'Close'], ['?', 'Show this help'],
  ]
  const examples = [
    ['tomorrow 17:00, next friday, 5 jan, in 2 weeks', 'Date and time'],
    ['every day, every 2 weeks on mon, every last day', 'Repeat'],
    ['every! 3 days', 'Repeat, counting from when you complete it'],
    ['#project /section', 'Where it goes'], ['@label', 'Label'], ['+name', 'Assign'], ['p1, p2, p3', 'Priority'],
  ]
</script>

<Modal title="Tips and shortcuts" {onclose} width={540}>
  <div class="help">
    <h3>Type these when adding a task</h3>
    <dl>{#each examples as [text, meaning]}<dt><code>{text}</code></dt><dd>{meaning}</dd>{/each}</dl>
    <p class="small muted">Click on a recognized word below the task name to keep it as plain text.</p>
    <h3>Keyboard shortcuts</h3>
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
