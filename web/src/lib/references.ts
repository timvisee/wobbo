// Links to other tasks. In text they are Markdown links to where the task opens, so that
// they also work in other apps. `&` in front of a name is the quick way to make one.

const MAX = 20_000

export const taskUrl = (id: string) => `${location.origin}/today?task=${id}`

/** The task that an address is about, if it's one of this server. */
export function taskIn(url: string): string | undefined {
  if (!url.startsWith(`${location.origin}/`)) return
  return new URL(url).searchParams.get('task') ?? undefined
}

/** A name can have marks that mean something in Markdown. */
export const linkTo = ({ id, name }: { id: string; name: string }) =>
  `[${name.slice(0, 400).replaceAll('[', '(').replaceAll(']', ')').replace(/[\\`*_~]/g, '\\$&')}](${taskUrl(id)})`

/** Add links to a description, other than those that are in there already. */
export function withLinks(description: string, tasks: { id: string; name: string }[]): string {
  let text = description
  for (const task of tasks) {
    if (text.includes(`task=${task.id}`)) continue
    const next = [text.trimEnd(), linkTo(task)].filter(Boolean).join('\n')
    if (next.length <= MAX) text = next
  }
  return text
}
