export class ApiError extends Error {
  constructor(
    message: string,
    /** Zero if the server could not be reached. */
    readonly status: number,
    /** Something in between answered with a page, most likely to sign in. */
    readonly blocked = false,
  ) {
    // The server writes them straight.
    super(message.replace(/(?<=\p{L})'(?=\p{L})/gu, '’'))
  }
}

export const isUnreachable = (error: unknown) => error instanceof ApiError && error.status === 0

/** Send a request, on behalf of a specific user if given. */
export async function api<T = void>(method: string, path: string, body?: unknown, user?: string, timeout?: number, at?: number): Promise<T> {
  const text = await apiText(method, path, body, user, timeout, at)
  try {
    return (text ? JSON.parse(text) : undefined) as T
  } catch {
    throw new ApiError("Can't reach the server", 0)
  }
}

/** The slowest connection that gets the time to send something large. */
const BYTES_PER_MS = 10

const apiText = async (method: string, path: string, body?: unknown, user?: string, timeout?: number, at?: number) =>
  (await answer(method, path, body, user, timeout, at)).text

/** Load something, unless it is still the version with this tag. */
export async function apiChanged<T>(path: string, known?: string): Promise<{ data?: T; tag?: string }> {
  const { text, tag, unchanged } = await answer('GET', path, undefined, undefined, undefined, undefined, known)
  if (unchanged) return { tag: known }
  try {
    return { data: JSON.parse(text), tag }
  } catch {
    throw new ApiError("Can't reach the server", 0)
  }
}

/** Gives up when nothing arrives for a while. */
async function answer(method: string, path: string, body?: unknown, user?: string, timeout = 20_000, at?: number, known?: string) {
  const headers: Record<string, string> = {}
  if (known) headers['if-none-match'] = known
  if (body !== undefined) headers['content-type'] = 'application/json'
  if (user) headers['x-wobbo-user'] = user
  // When it was done, if that is a while ago.
  const ago = at ? Date.now() - at : 0
  if (ago > 5000) headers['x-wobbo-ago'] = `${ago}`
  const sent = body === undefined ? undefined : JSON.stringify(body)
  const controller = new AbortController()
  const giveUp = () => controller.abort()
  let timer = setTimeout(giveUp, timeout + (sent?.length ?? 0) / BYTES_PER_MS)
  try {
    const response = await fetch(`/api${path}`, {
      method,
      headers,
      body: sent,
      signal: controller.signal,
      // Our server never does that here, so this leads to the login page of something else.
      redirect: 'manual',
    })
    // Something else answered, such as a proxy while the server is down.
    if (!response.headers.has('x-wobbo')) {
      const page = response.ok && response.headers.get('content-type')?.includes('html')
      throw new ApiError("Can't reach the server", 0, page || response.type === 'opaqueredirect')
    }
    let text = ''
    const reader = response.body?.getReader()
    const decoder = new TextDecoder()
    while (reader) {
      const { done, value } = await reader.read()
      text += decoder.decode(value, { stream: !done })
      if (done) break
      clearTimeout(timer)
      timer = setTimeout(giveUp, timeout)
    }
    const unchanged = !!known && response.status === 304
    if (response.ok || unchanged) return { text, tag: response.headers.get('etag') ?? undefined, unchanged }
    let message = `Something went wrong (${response.status})`
    try {
      message = JSON.parse(text).error ?? message
    } catch {
      // Not all errors come with an explanation.
    }
    throw new ApiError(message, response.status)
  } catch (error) {
    throw error instanceof ApiError ? error : new ApiError("Can't reach the server", 0)
  } finally {
    clearTimeout(timer)
  }
}
