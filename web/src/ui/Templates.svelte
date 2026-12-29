<script lang="ts">
  // All templates, to use, change or delete them.
  import { store } from '../lib/store.svelte'
  import { deleteTemplate, editTemplate, renameTemplate, templateDialog } from '../lib/template-actions.svelte'
  import { EXAMPLES, describe, firstDay } from '../lib/templates'
  import { color } from '../lib/theme.svelte'
  import type { Template } from '../lib/types'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'
  import Popover from './Popover.svelte'

  let renaming = $state<Template>()
  let name = $state('')
  function rename(event: SubmitEvent) {
    event.preventDefault()
    if (name.trim() && name.trim() !== renaming!.name) renameTemplate(renaming!, name.trim())
    renaming = undefined
  }
</script>

<section>
  <h2><Icon name="template" />Templates</h2>
  <p class="muted">Projects and tasks to use again, such as a packing list. Choose <em>Save as template</em> in the menu of a project or task to make one. They are just for you. <em>Edit</em> opens one as a project, so you can change it like any other and save it again.</p>
  <ul>
    {#each store.templates as template (template.id)}
      <li class="row">
        <span class="dot" style:background={color(template.data.color)}></span>
        <div class="grow"><span class="name">{template.name}</span><span class="small muted">{describe(template.data)}</span></div>
        <button type="button" class="btn" aria-label="Edit {template.name}" onclick={() => editTemplate(template, firstDay(template.data, store.today))}>Edit</button>
        <button type="button" class="btn" aria-label="Use {template.name}" onclick={() => (templateDialog.open = { use: true, template })}>Use</button>
        <Popover label="Actions for {template.name}">
          {#snippet button()}<Icon name="more" />{/snippet}
          {#snippet children(close)}
            <div class="menu">
              <button type="button" onclick={() => { close(); name = template.name; renaming = template }}><Icon name="template" size={16} />Rename</button>
              <hr />
              <button type="button" class="danger" onclick={() => { close(); deleteTemplate(template) }}><Icon name="trash" size={16} />Delete</button>
            </div>
          {/snippet}
        </Popover>
      </li>
    {/each}
  </ul>
</section>
<section>
  <h2>Examples</h2>
  <p class="muted">To get you started. Make a project from one, change it, and save it as a template of your own.</p>
  <ul>
    {#each EXAMPLES as template (template.name)}
      <li class="row">
        <span class="dot" style:background={color(template.data.color)}></span>
        <div class="grow"><span class="name">{template.name}</span><span class="small muted">{describe(template.data)}</span></div>
        <button type="button" class="btn" aria-label="Use {template.name}" onclick={() => (templateDialog.open = { use: true, template })}>Use</button>
      </li>
    {/each}
  </ul>
</section>
{#if renaming}
  <Modal title="Rename template" onclose={() => (renaming = undefined)} width={400}>
    <form onsubmit={rename}>
      <label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={name} /></label>
      <button class="btn primary">Save</button>
    </form>
  </Modal>
{/if}

<style>
  section + section { margin-top: 30px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  ul { margin: 10px 0 0; }
  li { gap: 12px; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
  .name { display: block; overflow-wrap: anywhere; }
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
</style>
