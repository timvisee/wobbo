<script lang="ts">
  // The question of `askFirst`. Each page has this once.
  import { onDestroy } from 'svelte'
  import { question, reply } from '../lib/question.svelte'
  import Modal from './Modal.svelte'

  const { asked } = $derived(question)
  const id = $props.id()
  onDestroy(() => reply(false))
</script>

{#if asked}
  {#key asked}
    <Modal title={asked.title} width={420} onclose={() => reply(false)}>
      <div class="body">
        <p id="{id}-text">{asked.text}</p>
        <div class="buttons">
          <button type="button" class={['btn', asked.danger ? 'delete' : 'primary']} data-autofocus={asked.danger ? undefined : ''} aria-describedby="{id}-text" onclick={() => reply(true)}>{asked.button}</button>
          <button type="button" class="btn" data-autofocus={asked.danger ? '' : undefined} aria-describedby="{id}-text" onclick={() => reply(false)}>Cancel</button>
        </div>
      </div>
    </Modal>
  {/key}
{/if}

<style>
  .body { display: grid; gap: 18px; padding: 4px 18px 18px; }
  p { overflow-wrap: anywhere; }
  .buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  .delete { background: var(--danger); color: var(--bg-raised); }
  @media (max-width: 760px) {
    .buttons { display: grid; }
    .btn { min-height: 46px; }
  }
</style>
