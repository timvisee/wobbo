// Links to other tasks. In text they are Markdown links to where the task opens, so that
// they also work in other apps. `&` in front of a name is the quick way to make one.
import { nameOf, plainOf } from './prose'

/** For a name. */
const MAX = 2000

export const taskUrl = (id: string) => `${location.origin}/today?task=${id}`

/** The task that an address is about, if it's one of this server. */
export function taskIn(url: string): string | undefined {
  if (!url.startsWith(`${location.origin}/`)) return
  return new URL(url).searchParams.get('task') ?? undefined
}

/** The same ones as in the apps. Others, such as a guest link, open next to this. */
const PAGES = ['today', 'inbox', 'upcoming', 'project', 'label', 'assigned', 'waiting', 'completed', 'plan', 'trash', 'activity', 'statistics']

/** Whether an address is a page of this server, for who is signed in. */
export function isPage(url: string): boolean {
  if (!url.startsWith(`${location.origin}/`)) return false
  const { pathname, search } = new URL(url)
  return !search && PAGES.includes(pathname.split('/')[1])
}

/** A name can have marks that mean something in Markdown. */
export const linkTo = ({ id, name }: { id: string; name: string }) =>
  `[${name.slice(0, 400).replaceAll('[', '(').replaceAll(']', ')').replace(/[\\`*_~]/g, '\\$&')}](${taskUrl(id)})`

const LINK = /(?<=^|\s)\[([^\[\]\n]{1,1000})\]\((https?:\/\/[^\s()<>]+)\)(?=[.,;:!?)]*(?:\s|$))/g

/** Let links to tasks go to what those became, by their old ID. */
export const relink = (text: string, became: { get: (id: string) => string | undefined }): string =>
  text.replace(/(https?:\/\/[^\s()<>]*\/today\?task=)([\w-]+)/g, (link, before: string, id: string) => (link.startsWith(taskUrl('')) && became.get(id) ? before + became.get(id) : link))

/** A name to edit, in which links to other tasks are `&` and what those are called. */
export function toTyped(content: string, find: (id: string) => { content: string } | undefined): { text: string; refs: { id: string; name: string }[] } {
  const refs: { id: string; name: string }[] = []
  const text = content.replace(LINK, (link, label: string, url: string) => {
    const id = taskIn(url)
    if (!id) return link
    const other = find(id)
    const name = (other ? nameOf(other) : plainOf(label)).replace(/\s+/g, ' ').trim()
    if (!name) return link
    refs.push({ id, name })
    return `&${name}`
  })
  return { text, refs }
}

/** A name can't be longer, so links are the first to go. */
export const fitting = (content: string): string => (content.length > MAX ? plainOf(content) : content)
