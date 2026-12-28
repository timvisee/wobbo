<script lang="ts">
  let { text }: { text: string } = $props()
  // Odd parts are the URLs.
  const parts = $derived(text.split(/(https?:\/\/[^\s<>"]*[^\s<>".,;:!?)\]'])/g))
</script>

{#each parts as part, i}{#if i % 2}<a href={part} target="_blank" rel="noopener noreferrer">{part}</a>{:else}{part}{/if}{/each}
