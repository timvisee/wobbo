import { loadValue, removeValues, saveValue } from './local'
import { stripJpeg, type Look } from './looks'
import { settings } from './settings.svelte'
import { store } from './store.svelte'
import { change, connection } from './sync.svelte'
import { toast } from './toasts.svelte'
import type { Project } from './types'

/** A look that is being chosen, which only shows here. */
export const preview = $state<{ project?: string; look: Look | null }>({ look: null })

export function lookOf({ id, look }: Pick<Project, 'id' | 'look'>): Look | null {
  if (preview.project === id) return preview.look
  return settings().looks ? (look ?? null) : null
}

/** The look that everyone sees who didn't choose their own. */
export const sharedLook = (project: Project): Look | null => (project.own_look ? project.shared_look : project.look) ?? null

type Saved = { look: Look | null; picture?: string }

/** Change the look for everyone, or only for this user. A new picture comes along as data URL. */
export async function setLook(project: Project, look: Look | null, onlyMe: boolean, picture?: string) {
  const { id, name } = project
  // The server only keeps the ones in use, so hold on to those for undoing.
  const hold = async (look: Look | null): Promise<Saved> => ({ look, picture: look?.image ? await findImage(id, look.image).catch(() => undefined) : undefined })
  const shared = $state.snapshot(sharedLook(project)) as Look | null
  const own = project.own_look ? await hold(($state.snapshot(project.look) ?? null) as Look | null) : undefined
  const before = onlyMe ? undefined : await hold(shared)

  const save = (path: string, next: Saved | undefined, apply: (project: Project) => void) => {
    if (next?.look?.image && next.picture) void keep(next.look.image, next.picture)
    change(next ? 'PUT' : 'DELETE', `/projects/${id}/${path}`, next && { look: next.look, data: next.picture?.split(',')[1] }, () => {
      const project = store.projects.find((project) => project.id === id)
      if (project) apply(project)
    }, `the look of ${name}`)
  }
  const saveOwn = (next?: Saved) => save('own-look', next, (project) => {
    const shared = sharedLook(project)
    Object.assign(project, next ? { look: next.look, own_look: true, shared_look: shared } : { look: shared, own_look: undefined, shared_look: undefined })
  })
  const saveShared = (next: Saved) => save('look', next, (project) => Object.assign(project, { look: next.look, own_look: undefined, shared_look: undefined }))

  // The same as the others isn't a look of their own.
  if (onlyMe) saveOwn(JSON.stringify(look) === JSON.stringify(shared) ? undefined : { look, picture })
  else saveShared({ look, picture })
  toast('Look saved', {
    undo: () => {
      if (before) saveShared(before)
      if (own || onlyMe) saveOwn(own)
    },
  })
}

// Pictures. They are stored along with the other data, to have them offline and
// to forget them when signing out.

const PREFIX = 'image:'
/** Pictures that are on screen, as data URLs. */
const shown = $state<Record<string, string>>({})
export const imageOf = (look: Look | null) => shown[look?.image ?? '']

async function keep(image: string, picture: string) {
  shown[image] = picture
  await saveValue(PREFIX + image, picture).catch(() => {})
}
export const showImage = (image: string, picture: string) => void (shown[image] = picture)

const toDataUrl = (blob: Blob) => new Promise<string>((resolve, reject) => {
  const reader = new FileReader()
  reader.onload = () => resolve(reader.result as string)
  reader.onerror = () => reject(reader.error)
  reader.readAsDataURL(blob)
})

/** Get a picture that is stored here, or else from the server. */
async function findImage(projectId: string, image: string): Promise<string | undefined> {
  if (shown[image]) return shown[image]
  const stored = await loadValue<string>(PREFIX + image).catch(() => undefined)
  if (stored) return stored
  const response = await fetch(`/api/projects/${projectId}/images/${image}`, { signal: AbortSignal.timeout(20_000) })
  if (!response.ok || response.headers.get('content-type') !== 'image/jpeg') return
  const picture = await toDataUrl(await response.blob())
  // Not when signing out in the meantime.
  if (connection.loaded) await saveValue(PREFIX + image, picture).catch(() => {})
  return picture
}

export async function loadImage(projectId: string, image: string) {
  const picture = await findImage(projectId, image).catch(() => undefined)
  if (picture) shown[image] = picture
}

let keeping = false
let again = false
/** Have all pictures at hand, and drop those that are no longer in use. */
export async function keepImages() {
  again = true
  if (keeping) return
  keeping = true
  try {
    while (again) {
      again = false
      const used = store.projects.flatMap(({ id, look }) => (look?.image ? [{ id, image: look.image }] : []))
      const names = new Set(used.map(({ image }) => PREFIX + image))
      await removeValues((key) => key.startsWith(PREFIX) && !names.has(key))
      for (const { id, image } of used) {
        if (!connection.loaded) return
        // One that was gone for a moment can still be on screen.
        if (shown[image]) await saveValue(PREFIX + image, shown[image])
        else await findImage(id, image).catch(() => {})
      }
    }
  } catch {
    // Without storage. They load when needed.
  } finally {
    keeping = false
  }
}

const MAX_SIDE = 1600
const MAX_BYTES = 600_000

/** Make a picture small enough to use. This leaves nothing but what you see. */
export async function shrink(file: Blob): Promise<string> {
  let bitmap: ImageBitmap
  try {
    if (file.size > 50_000_000) throw new Error()
    bitmap = await createImageBitmap(file)
  } catch {
    throw new Error("This picture can't be used here. Try a JPEG or PNG.")
  }
  const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height))
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(bitmap.width * scale))
  canvas.height = Math.max(1, Math.round(bitmap.height * scale))
  const context = canvas.getContext('2d')!
  context.fillStyle = '#fff'
  context.fillRect(0, 0, canvas.width, canvas.height)
  context.imageSmoothingQuality = 'high'
  context.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  bitmap.close()
  for (const quality of [0.82, 0.7, 0.55, 0.4, 0.25]) {
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/jpeg', quality))
    if (!blob) break
    const bytes = stripJpeg(new Uint8Array(await blob.arrayBuffer()))
    if (bytes.length <= MAX_BYTES) return toDataUrl(new Blob([bytes], { type: 'image/jpeg' }))
  }
  throw new Error('This picture is too detailed to use. Try another one.')
}
