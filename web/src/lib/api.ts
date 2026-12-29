export class ApiError extends Error {
  constructor(
    message: string,
    /** Zero if the server could not be reached. */
    readonly status: number,
  ) {
    super(message)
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

/** The answer as it is, to compare it with an earlier one. */
export async function apiText(method: string, path: string, body?: unknown, user?: string, timeout = 20_000, at?: number): Promise<string> {
  const headers: Record<string, string> = {}
  if (body !== undefined) headers['content-type'] = 'application/json'
  if (user) headers['x-wobbo-user'] = user
  // When it was done, if that is a while ago.
  const ago = at ? Date.now() - at : 0
  if (ago > 5000) headers['x-wobbo-ago'] = `${ago}`
  try {
    const response = await fetch(`/api${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(timeout),
    })
    // Something else answered, such as a proxy while the server is down.
    if (!response.headers.has('x-wobbo')) throw new Error()
    const text = await response.text()
    if (response.ok) return text
    let message = `Something went wrong (${response.status})`
    try {
      message = JSON.parse(text).error ?? message
    } catch {
      // Not all errors come with an explanation.
    }
    throw new ApiError(message, response.status)
  } catch (error) {
    throw error instanceof ApiError ? error : new ApiError("Can't reach the server", 0)
  }
}
