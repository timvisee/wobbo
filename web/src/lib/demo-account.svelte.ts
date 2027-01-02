// What someone can do with the demo account that they are in.

import { askFirst } from './question.svelte'
import { store } from './store.svelte'
import { request } from './sync.svelte'
import { toast } from './toasts.svelte'

/** Whether they just asked how to use it on another device, for the settings to show that. */
export const devices = $state({ wanted: false })

/** Without typing the address, as there is little to lose. */
export async function deleteDemo() {
  if (!(await askFirst({ title: 'Delete this demo now?', text: 'With everything in it, on all of your devices. This can’t be undone.', button: 'Delete demo', danger: true }))) return
  if (await request('POST', '/me/delete', { email: store.user!.email })) toast('Your demo is deleted')
}
