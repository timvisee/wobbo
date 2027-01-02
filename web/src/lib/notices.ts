// The panel with notifications: what others did that is about you, and what is due.

import { formatTime, inText } from './dates'
import { plainOf } from './prose'

export interface Notice {
  id: string
  kind: 'due' | 'assigned' | 'turn' | 'comment' | 'joined' | 'added' | 'owner' | 'same' | 'sync' | 'sync_off' | 'problem'
  task_id: string | null
  project_id: string
  /** The name of the task or project. */
  name: string
  actor_id: string | null
  actor: string | null
  /** The start of a comment. */
  body: string
  due: string | null
  at: number
  read_at: number | null
}

export interface NoticePage {
  items: Notice[]
  next_cursor: string | null
}

/** Of the same kind, when someone assigns a whole list at once. */
export interface NoticeGroup {
  first: Notice
  ids: string[]
  unread: boolean
}

const TOGETHER_MS = 10 * 60_000
/** Fewer than this are shown by themselves. */
const FEW = 4

export function groupNotices(items: Notice[], isRead: (item: Notice) => boolean): NoticeGroup[] {
  const groups: Notice[][] = []
  for (const item of items) {
    const last = groups.at(-1)?.at(-1)
    const same = last && item.kind === 'assigned' && last.kind === 'assigned' && last.actor_id === item.actor_id && last.actor === item.actor
    if (same && last.at - item.at < TOGETHER_MS && isRead(last) === isRead(item)) groups.at(-1)!.push(item)
    else groups.push([item])
  }
  return groups
    .flatMap((group) => (group.length < FEW ? group.map((item) => [item]) : [group]))
    .map((group) => ({ first: group[0], ids: group.map(({ id }) => id), unread: !isRead(group[0]) }))
}

/** Something stopped working, and these can't be turned off. This is where to do something about it. */
export const PROBLEMS: Partial<Record<Notice['kind'], string>> = { sync: '/settings/data', sync_off: '/settings/data', problem: '/admin' }

/** The first line, which is the name of the task for most. */
export function titleOf({ kind, name, body }: Notice): string {
  switch (kind) {
    case 'sync': return 'Syncing needs your attention'
    case 'sync_off': return 'Syncing is turned off'
    case 'problem': return body.split('\n')[0]
    default: return name
  }
}

/** What happened, for below the name. */
export function describeNotice({ kind, actor, body, due }: Notice, today: string): string {
  const who = actor || 'Someone'
  switch (kind) {
    case 'assigned': return `${who} assigned this to you`
    case 'turn': return 'It’s your turn'
    case 'comment': return `${who}: ${plainOf(body)}`
    case 'sync': case 'sync_off': return body
    // After the title.
    case 'problem': return body.slice(body.indexOf('\n') + 1)
    case 'joined': return `${who} joined this project`
    case 'added': return `${who} added you to this project`
    case 'owner': return `${who} made you the owner of this project`
    case 'same': return `${who} has this project too. Share it with them, so you both use the same one`
    case 'due': {
      const [date, time] = (due ?? '').split('T')
      return time ? `Due ${date === today ? '' : `${inText(date, today)} `}at ${formatTime(time)}` : 'Due'
    }
  }
}

/** What stays unread after reading these. There is one for each notification. */
export function without(unread: string[], subjects: string[]): string[] {
  const left = [...unread]
  for (const subject of subjects) {
    const index = left.indexOf(subject)
    if (index >= 0) left.splice(index, 1)
  }
  return left
}
