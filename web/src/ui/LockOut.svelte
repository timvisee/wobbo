<script lang="ts">
  // For a new password after someone else got in, who may have left another way to come back.
  let { checked = $bindable() }: { checked: boolean } = $props()
  const id = $props.id()
</script>

<div class={['lock-out', { checked }]}>
  <label><input type="checkbox" aria-describedby="{id}-about" bind:checked /><strong>Someone else got into my account</strong></label>
  <div id="{id}-about" class="muted">
    {#if checked}
      <p>This is turned off too, as they could still use it:</p>
      <ul>
        <li>API keys and webhooks</li>
        <li>Guest links, invites and wall displays</li>
        <li>The calendar link, syncing and ntfy</li>
      </ul>
      <p>You can set it up again later.</p>
    {:else}<p>Also close every other way in.</p>{/if}
  </div>
</div>

<style>
  .lock-out { width: 100%; padding: 11px 13px 12px; border: 1px solid var(--line); border-radius: 10px; font-size: 14px; line-height: 1.45; }
  .checked { border-color: color-mix(in srgb, var(--accent) 45%, var(--line)); background: color-mix(in srgb, var(--accent) 5%, transparent); }
  label { display: flex; align-items: flex-start; gap: 9px; }
  label input { flex: none; margin-top: 1px; }
  strong { font-weight: 600; }
  /* Below the text, not the box. */
  .muted { padding-left: 27px; font-size: 13.5px; }
  ul { margin: 4px 0; padding-left: 18px; list-style: disc; }
</style>
