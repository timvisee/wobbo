// What a link to the Android app looks like, see `android/…/data/Links.kt`.

/** Only the app listens to addresses that start with this. */
export const APP = 'com.timvisee.wobbo:'

/** Pages that the app has too. The rest is easier here, or can only be done here. */
const PAGES = ['', 'today', 'inbox', 'upcoming', 'project', 'label', 'assigned', 'waiting', 'completed', 'plan', 'trash', 'activity', 'statistics']

/** The same page in the app, for the same person. Nothing if it doesn't have that. */
export function appLink(origin: string, path: string, task: string | null, user: string): string | undefined {
  if (!PAGES.includes(path.split('/')[1] ?? '')) return undefined
  return `${APP}/open?${new URLSearchParams({ server: origin, page: task ? `/task/${task}` : path, user })}`
}
