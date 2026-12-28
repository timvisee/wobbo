<script lang="ts">
  import { untrack } from 'svelte'
  import { go } from '../lib/router.svelte'
  import { change } from '../lib/store.svelte'
  import { COLORS } from '../lib/theme.svelte'
  import type { Project } from '../lib/types'
  import Modal from './Modal.svelte'

  let { project, onclose }: { project?: Project; onclose: () => void } = $props()

  let input = $state(
    untrack(() => ({
      name: project?.name ?? '',
      color: project?.color ?? Object.keys(COLORS)[1 + Math.floor(Math.random() * 9)],
      layout: project?.layout ?? 'list',
    })),
  )

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (project) {
      if (await change('PATCH', `/projects/${project.id}`, input)) onclose()
    } else {
      const created = await change<{ id: string }>('POST', '/projects', input)
      if (!created) return
      onclose()
      go(`/project/${created.id}`)
    }
  }
</script>

<Modal title={project ? 'Edit project' : 'New project'} {onclose} width={400}>
  <form onsubmit={submit}>
    <label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={input.name} /></label>
    <fieldset>
      <legend>Color</legend>
      {#each Object.entries(COLORS) as [name, value]}
        <input type="radio" name="color" aria-label={name} title={name} value={name} bind:group={input.color} style:--color={value} />
      {/each}
    </fieldset>
    <fieldset>
      <legend>Layout</legend>
      <label class="row"><input type="radio" name="layout" value="list" bind:group={input.layout} />List</label>
      <label class="row"><input type="radio" name="layout" value="board" bind:group={input.layout} />Board</label>
    </fieldset>
    <button class="btn primary">{project ? 'Save' : 'Create project'}</button>
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
  fieldset { border: 0; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 8px 14px; }
  legend { font-weight: 600; font-size: 14px; padding-bottom: 6px; }
  [name='color'] { appearance: none; width: 24px; height: 24px; margin: 0; border-radius: 50%; background: var(--color); cursor: pointer; }
  [name='color']:checked { outline: 2px solid var(--color); outline-offset: 2px; }
</style>
