<script lang="ts">
  // Pick a project and optionally one of its sections.
  import { untrack } from 'svelte'
  import { fold } from '../lib/fold'
  import { activeProjects, sectionsOf } from '../lib/store.svelte'
  import { color } from '../lib/theme.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    projectId: string
    sectionId: string | null
    onpick: (projectId: string, sectionId: string | null) => void
  }
  let { projectId, sectionId, onpick }: Props = $props()

  // It stays there after picking another.
  const current = untrack(() => projectId)
  let filter = $state('')
  const wanted = $derived(fold(filter.trim()))
  const isExact = ({ name, section }: { name: string; section: { name: string } | null }) => !!wanted && fold(section?.name ?? name) === wanted
  const options = $derived(
    // Mostly to move to another section, so where it is now comes first.
    activeProjects()
      .toSorted((a, b) => Number(b.id === current) - Number(a.id === current))
      .flatMap((project) => [
        { project, section: null, name: project.name },
        ...sectionsOf(project.id).map((section) => ({ project, section, name: `${project.name} ${section.name}` })),
      ])
      .filter(({ name }) => fold(name).includes(wanted))
      // Enter picks the first one.
      .toSorted((a, b) => Number(isExact(b)) - Number(isExact(a))),
  )
  const pick = (index: number) => {
    const option = options[index]
    if (option) onpick(option.project.id, option.section?.id ?? null)
  }
</script>

<div class="menu">
  <input class="field" data-autofocus placeholder="Find a project" aria-label="Find a project" bind:value={filter}
    onkeydown={(event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); if (filter.trim()) pick(0) } }} />
  <div class="options">
    {#each options as { project, section }, i (section?.id ?? project.id)}
      <button type="button" aria-pressed={project.id === projectId && (section?.id ?? null) === sectionId} class={{ nested: section, active: wanted && i === 0 }} onclick={() => pick(i)}>
        {#if section}<span class="muted">/</span>{:else}<span class="dot" style:background={color(project.color)}></span>{/if}
        <span class="truncate">{section?.name ?? project.name}</span>
        {#if project.id === projectId && (section?.id ?? null) === sectionId}<span class="end"><Icon name="check" size={16} /></span>{/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .menu { width: 250px; }
  .field { margin-bottom: 4px; }
  .options { max-height: 260px; overflow: auto; }
  .nested { padding-left: 24px !important; }
</style>
