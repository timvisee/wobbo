/** What went wrong with single sign-on, once. The server puts it in a cookie, as anyone can make a link with their own text. */
export function takeSsoError(): string {
  const cookie = document.cookie.split('; ').find((cookie) => cookie.startsWith('sso_error='))
  if (!cookie) return ''
  document.cookie = 'sso_error=; path=/; max-age=0'
  return new URLSearchParams(cookie).get('sso_error') ?? ''
}
