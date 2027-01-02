// Loads everything from an account at another app, through its API. This goes
// straight from the browser to there, so our server never gets to see the token.

import { collect, readLabels, readLists, type Lists } from './import-data'
import type { Import } from './import'
import { ImportError, type Context } from './importing'

/** Where someone finds their token. */
export const TOKEN_PAGE = 'https://app.todoist.com/app/settings/integrations/developer'
const API = 'https://api.todoist.com/api/v1'

export interface Choices {
  completed: boolean
  archived: boolean
  comments: boolean
  labels: boolean
}

interface Loading extends Choices {
  token: string
  signal: AbortSignal
  /** Tells what is going on, and how many tasks there are so far. */
  progress: (text: string, count?: number) => void
}

const DAY = 86_400_000
/** The longest period that completed tasks can be loaded for at once is three months. */
const PERIOD = 85 * DAY
/** Requests at the same time. */
const AT_ONCE = 4

class Refused extends ImportError {
  constructor(readonly status: number) {
    super(status === 401 || status === 403 ? 'This token isn’t accepted. Copy it again, without spaces around it' : `The other app gave an error (${status}). Try again later`)
  }
}

export async function loadAccount({ token, signal, progress, ...choices }: Loading, context: Context): Promise<Import> {
  /** Completed tasks, from all requests. */
  let count = 0
  const ask = async (path: string, body?: URLSearchParams): Promise<Record<string, unknown>> => {
    for (let tries = 1; ; tries++) {
      let response: Response
      try {
        response = await fetch(`${API}${path}`, { method: body ? 'POST' : 'GET', body, headers: { Authorization: `Bearer ${token}` }, signal, credentials: 'omit', referrerPolicy: 'no-referrer' })
      } catch (error) {
        if (signal.aborted) throw error
        throw new ImportError('The other app can’t be reached. Check your connection, and whether something blocks it')
      }
      const content = await response.json().catch(() => ({}))
      if (response.ok) return content
      // Asked too much. It says how long to wait.
      if (response.status !== 429 || tries > 5) throw new Refused(response.status)
      progress('Waiting, the other app limits the speed…', count)
      await sleep(Math.min(Number(content.error_extra?.retry_after) || 10, 120) * 1000, signal)
    }
  }
  /** Everything in a list that comes in pages. */
  const pages = async (path: string, params: Record<string, string>, onpage?: (count: number) => void) => {
    const found: unknown[] = []
    for (let cursor = ''; ; ) {
      const page = await ask(`${path}?${new URLSearchParams({ ...params, limit: '200', ...(cursor && { cursor }) })}`)
      const items = page.results ?? page.items
      if (Array.isArray(items)) {
        found.push(...items)
        onpage?.(items.length)
      }
      if (typeof page.next_cursor !== 'string' || !page.next_cursor) return found
      cursor = page.next_cursor
    }
  }

  const lists: Lists = {}
  const problems: string[] = []
  progress('Loading projects and tasks…')
  const types = ['user', 'projects', 'sections', 'items', 'labels', 'collaborators', ...(choices.comments ? ['notes'] : [])]
  const all = await ask('/sync', new URLSearchParams({ sync_token: '*', resource_types: JSON.stringify(types) }))
  collect(lists, '', all)
  const user = all.user as { id?: string; joined_at?: string } | undefined

  if (choices.archived) {
    progress('Loading archived projects…')
    const projects = (await pages('/projects/archived', {})) as { id: string; name?: string }[]
    collect(lists, 'projects', projects.map((project) => ({ ...project, is_archived: true })))
    await each(projects, async ({ id, name }) => {
      try {
        const [tasks, sections] = await Promise.all([pages('/tasks', { project_id: id }), pages('/sections', { project_id: id })])
        collect(lists, 'tasks', tasks)
        collect(lists, 'sections', sections)
      } catch (error) {
        if (!(error instanceof Refused)) throw error
        problems.push(`The open tasks of the archived project “${name}” couldn’t be loaded`)
      }
    })
  }

  if (choices.completed) {
    const now = Date.now()
    const start = Math.max(Date.parse(user?.joined_at ?? '') || 0, now - 20 * 365 * DAY)
    const periods: number[] = []
    for (let until = now + DAY; until > start; until -= PERIOD) periods.push(until)
    progress('Loading completed tasks…')
    await each(periods, async (until) => {
      const params = { since: time(until - PERIOD), until: time(until) }
      try {
        const tasks = await pages('/tasks/completed/by_completion_date', params, (more) => {
          count += more
          progress('Loading completed tasks…', count)
        })
        collect(lists, 'completed', tasks)
      } catch (error) {
        // Some subscriptions only give the most recent ones.
        if (!(error instanceof Refused)) throw error
        problems.push(`Tasks that were completed from ${params.since.slice(0, 10)} to ${params.until.slice(0, 10)} couldn’t be loaded`)
      }
    })
  }

  const found = readLists(lists, context, user?.id)
  // Left out, rather than telling that they have none.
  if (!choices.labels) for (const { task } of found.flatMap((project) => project.tasks)) delete task.labels
  return { projects: found, labels: choices.labels ? readLabels(lists) : [], templates: [], settings: {}, problems: problems.sort() }
}

/** Without fractions of seconds. */
const time = (at: number) => new Date(at).toISOString().replace(/\.\d+/, '')

const sleep = (ms: number, signal: AbortSignal) => new Promise<void>((resolve, reject) => {
  signal.throwIfAborted()
  const timer = setTimeout(resolve, ms)
  signal.addEventListener('abort', () => { clearTimeout(timer); reject(signal.reason) }, { once: true })
})

/** Go through a list, some at the same time. */
async function each<T>(items: T[], run: (item: T) => Promise<void>) {
  const left = [...items]
  await Promise.all(Array.from({ length: AT_ONCE }, async () => {
    for (let item = left.shift(); item !== undefined; item = left.shift()) await run(item)
  }))
}
