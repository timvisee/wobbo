<script lang="ts" module>
  import { keep } from '../lib/keep'
  import type { Component } from 'svelte'
  import { connection, isReachable } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'

  type Load = () => Promise<{ default: Component<any> }>
  /** What was loaded before shows right away. */
  const loaded = new Map<Load, Component<any>>()

  /** After an upgrade of the server, parts of the version that is open may be gone. The new one has them. */
  async function startOver(): Promise<boolean> {
    const last = Number(sessionStorage.getItem('started-over') ?? 0)
    if (!connection.online || connection.unsaved || Math.abs(Date.now() - last) < 60_000) return false
    // Or the connection is gone, and the page would be as well.
    if (!(await isReachable())) return false
    // Or it would go on forever.
    if (!keep('started-over', `${Date.now()}`, sessionStorage)) return false
    location.reload()
    return true
  }
</script>

<script lang="ts">
  // Part of the app that isn't needed to start, so it's loaded when it is shown.
  // The service worker has all of them, for when there is no connection.
  import Loading from './Loading.svelte'

  /** `load` has to be the same function every time. A `dialog` shows nothing while it loads. */
  let { load, dialog = false, onclose, ...rest }: { load: Load; dialog?: boolean; onclose?: () => void; [prop: string]: unknown } = $props()

  let failed = $state(false)
  // svelte-ignore state_referenced_locally
  let Part = $state.raw<Component<any> | undefined>(loaded.get(load))
  // svelte-ignore state_referenced_locally
  if (!Part) attempt()

  async function attempt() {
    failed = false
    try {
      const part = await load()
      loaded.set(load, part.default)
      Part = part.default
    } catch {
      if (await startOver()) return
      failed = true
      if (!dialog) return
      toast('This couldn’t be loaded', { error: true })
      onclose?.()
    }
  }
</script>

{#if Part}<Part {...rest} {onclose} />
{:else if !dialog}<Loading {failed} retry={attempt} />{/if}
