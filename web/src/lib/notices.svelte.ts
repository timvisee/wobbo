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

export const addNotice = (user: string, text: string, content?: string) =>
  save([...load(), { id: Date.now() + Math.random(), user, text, content }].slice(-50))
export const dismissNotice = (id: number) => save(load().filter((notice) => notice.id !== id))
export const clearNotices = () => save([])
addEventListener('storage', ({ key }) => {
  if (key === KEY) notices.all = load()
})
