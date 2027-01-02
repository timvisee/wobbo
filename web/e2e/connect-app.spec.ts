// Signing in to the Android app, which happens in the browser.
import { createHash } from 'node:crypto'
import { PASSWORD, expect, test } from './app'

const VERIFIER = 'a secret that only the app knows'
const PATH = `/connect-app?${new URLSearchParams({ challenge: createHash('sha256').update(VERIFIER).digest('base64url'), state: 'abc', device: 'Pixel 9' })}`

test('signing in from the app asks first, and hands over a code', async ({ app }) => {
  const { page } = app
  await app.page.context().clearCookies()
  await page.goto(app.url + PATH)
  await page.getByLabel('Email').fill('anna@example.com')
  await page.getByLabel('Password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.getByText('Use Wobbo on Pixel 9 as Anna?')).toBeVisible()
  await page.getByRole('button', { name: 'Continue to the app' }).click()
  const link = page.getByRole('link', { name: 'Open the app' })
  const address = new URL((await link.getAttribute('href'))!)
  expect(address.protocol).toBe('com.timvisee.wobbo:')
  expect(address.searchParams.get('state')).toBe('abc')
  const response = await page.request.post(app.url + '/api/auth/app/token', { data: { code: address.searchParams.get('code'), verifier: VERIFIER } })
  expect(response.status()).toBe(204)
})

test('a link that is not complete says so', async ({ app }) => {
  await app.page.goto(app.url + '/connect-app')
  await expect(app.page.getByText('This link isn’t complete')).toBeVisible()
})

test('signing in again only takes the password', async ({ app, isMobile }) => {
  const { page } = app
  await page.context().clearCookies()
  await page.goto(`${app.url}${PATH}&email=anna%40example.com`)
  await expect(page.getByLabel('Email')).toHaveValue('anna@example.com')
  if (!isMobile) await expect(page.getByLabel('Password')).toBeFocused()
  await page.getByLabel('Password').fill(PASSWORD)
  await page.keyboard.press('Enter')
  await expect(page.getByText('Use Wobbo on Pixel 9 as Anna?')).toBeVisible()
})

test('signing in again says when someone else uses the browser', async ({ app }) => {
  const { page } = app
  await page.goto(`${app.url}${PATH}&email=sam%40example.com`)
  await expect(page.getByText('You’re signed in as Anna here')).toBeVisible()
  await page.screenshot({ path: 'test-results/other-account.png' })
  await page.getByRole('button', { name: 'Sign in as sam@example.com' }).click()
  await expect(page.getByLabel('Email')).toHaveValue('sam@example.com')
  // Or as who is here anyway.
  await page.getByLabel('Email').fill('anna@example.com')
  await page.getByLabel('Password').fill(PASSWORD)
  await page.keyboard.press('Enter')
  await page.getByRole('button', { name: 'use the app as Anna' }).click()
  await expect(page.getByRole('link', { name: 'Open the app' })).toBeVisible()
})
