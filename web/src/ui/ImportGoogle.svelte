<script lang="ts">
  // Explains how to get a file from Google, which has no simple key for this.
  import Modal from './Modal.svelte'
  import Loading from './Loading.svelte'

  let { busy, onchoose, onclose }: { busy: boolean; onchoose: () => void; onclose: () => void } = $props()
</script>

<Modal title="Import from Google Tasks" {onclose}>
  <div class="body">
    <p class="muted">Google gives you a file with all of your lists, including completed tasks.</p>
    <ol>
      <li><a class="link" href="https://takeout.google.com/" target="_blank" rel="noopener noreferrer">Open Google Takeout</a> and sign in there.</li>
      <li>Choose <strong>Deselect all</strong>, and then only tick <strong>Tasks</strong>.</li>
      <li>Go on to the next step, keep the file type on <strong>.zip</strong> and create the export. Google emails you when it’s ready, which can take minutes or hours.</li>
      <li>Download the file, and choose it here. You don’t have to unpack it.</li>
    </ol>
    <p class="small muted">Times and how often tasks repeat don’t come along, only their dates. Starred tasks get the highest priority. When you import a newer file later on, only what is new is added.</p>
    {#if busy}<Loading small text="Reading the file…" />{/if}
    <div class="row end">
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      <button type="button" class="btn primary" disabled={busy} onclick={onchoose}>Choose the file</button>
    </div>
  </div>
</Modal>

<style>
  .body { display: grid; gap: 14px; padding: 6px 18px 18px; }
  p { margin: 0; }
  ol { display: grid; gap: 10px; margin: 0; padding-left: 20px; }
  .end { justify-content: flex-end; gap: 8px; }
</style>
