// Drawings for the top of projects. Each is a file of its own, as a page shows one
// at a time. Made by design/headers, which the Android app uses too.

/** Which shade, a path, how opaque, and how wide if it's a line. */
export type Shape = [shade: string, path: string, opacity?: number, width?: number]

const files = import.meta.glob<Shape[]>('../headers/*.json', { import: 'default' })
let drawings = $state.raw<Record<string, Shape[]>>({})
const loading = new Set<string>()

export const drawingOf = (name: string): Shape[] | undefined => drawings[name]
export async function loadDrawing(name: string) {
  const load = files[`../headers/${name}.json`]
  if (!load || loading.has(name)) return
  loading.add(name)
  try {
    const shapes = await load()
    drawings = { ...drawings, [name]: shapes }
  } catch {
    // Only decoration. Another page that shows it tries again.
    loading.delete(name)
  }
}
