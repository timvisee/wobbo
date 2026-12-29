// Messages about changes that didn't work out. Unlike toasts these stay until
// they are dismissed, as it often happens while nobody is looking.

export interface Notice {
  id: number
  user: string
  text: string
  /** What was written, so that it isn't lost. */
  content?: string
}

const KEY = 'notices'

function load(): Notice[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '[]')
  } catch {
    return []
  }
}

export const notices = $state({ all: load() })

function save(all: Notice[]) {
  notices.all = all
  try {
    localStorage.setItem(KEY, JSON.stringify(all))
  } catch {
    // Full or blocked, so only show them here.
  }
}

/** Several changes to the same thing can fail in the same way, which is only worth telling once. */
export function addNotice(user: string, text: string, content?: string) {
  const others = load().filter((notice) => notice.user !== user || notice.text !== text || notice.content !== content)
  save([...others, { id: Date.now() + Math.random(), user, text, content }].slice(-50))
}
export const dismissNotice = (id: number) => save(load().filter((notice) => notice.id !== id))
export const dismissNotices = (user: string) => save(load().filter((notice) => notice.user !== user))
export const clearNotices = () => save([])
addEventListener('storage', ({ key }) => {
  if (key === KEY) notices.all = load()
})
