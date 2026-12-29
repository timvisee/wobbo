import { expect, test } from './app'

test('shows that a page is loading, and when that fails', async ({ app }) => {
  const { page } = app
  // In the page itself, as requests can go through a service worker.
  await page.addInitScript(() => {
    const real = window.fetch
    window.fetch = async (input, init) => {
      const { pathname } = new URL(input instanceof Request ? input.url : input, location.href)
      if (['/api/trash', '/api/admin/options', '/api/me/sessions'].includes(pathname)) await new Promise((done) => window.addEventListener('go', done, { once: true }))
      if (pathname === '/api/admin/options') return new Response('{"error":"Broken"}', { status: 500, headers: { 'x-wobbo': '1' } })
      return real(input, init)
    }
  })
  const proceed = () => page.evaluate(() => dispatchEvent(new Event('go')))
  const loading = page.getByRole('progressbar', { name: 'Loading' })
  await app.open('/trash', 'Trash')
  await expect(loading).toBeVisible()
  await expect(page.getByText('The trash is empty')).toHaveCount(0)
  await proceed()
  await expect(page.getByText('The trash is empty')).toBeVisible()
  await expect(loading).toHaveCount(0)
  await app.open('/settings/account', 'Settings')
  await expect(loading).toBeVisible()
  await proceed()
  await expect(page.getByText('This device')).toBeVisible()
  await expect(loading).toHaveCount(0)
  await app.open('/admin/settings', 'Administration')
  await expect(loading).toBeVisible()
  await proceed()
  await expect(page.getByText('This couldn’t be loaded')).toBeVisible()
  await expect(loading).toHaveCount(0)
})
