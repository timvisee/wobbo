import { createHmac } from 'node:crypto'
import { expect, newPerson, PASSWORD, test, type App } from './app'

/** What an authenticator app shows, now or some periods later. */
function totp(secret: string, later = 0) {
  const bits = [...secret].map((char) => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(char).toString(2).padStart(5, '0')).join('')
  const time = Buffer.alloc(8)
  time.writeBigInt64BE(BigInt(Math.floor(Date.now() / 30_000) + later))
  const hash = createHmac('sha1', Buffer.from(bits.match(/.{8}/g)!.map((byte) => parseInt(byte, 2)))).update(time).digest()
  return String((hash.readUInt32BE(hash[19] & 15) & 0x7fffffff) % 1_000_000).padStart(6, '0')
}

/** A dialog that fits shouldn't have a scroll bar. */
const fits = ({ dialog }: App) => expect.poll(() => dialog.evaluate((element) => element.scrollHeight - element.clientHeight)).toBe(0)

async function setUp(app: App) {
  const { page, dialog } = app
  await app.open('/settings/account', 'Settings')
  await page.getByRole('button', { name: 'Set up' }).click()
  await fits(app)
  await dialog.getByLabel('Your password, to confirm').fill(PASSWORD)
  await dialog.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByRole('img', { name: 'QR code for your authenticator app' })).toBeVisible()
  await fits(app)
  const secret = await dialog.getByLabel('Key').inputValue()
  await expect(dialog.getByRole('link', { name: 'Open your app' })).toHaveAttribute('href', `otpauth://totp/Wobbo:${encodeURIComponent('anna@example.com')}?secret=${secret}&issuer=Wobbo`)
  await dialog.getByRole('button', { name: 'Continue' }).click()
  const codes = (await dialog.getByLabel('Backup codes').inputValue()).split(/\s+/)
  expect(codes).toHaveLength(10)
  await fits(app)
  // They have to be saved first.
  await expect(dialog.getByRole('button', { name: 'Continue' })).toBeDisabled()
  await dialog.getByLabel('I saved these codes').check()
  await dialog.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByRole('button', { name: 'Turn on' })).toBeVisible()
  await fits(app)
  return { secret, codes }
}

test('signs in with a code from an app, or a backup code', async ({ app, browser }) => {
  const { page, dialog } = app
  const { secret, codes } = await setUp(app)
  await dialog.getByLabel('Code').fill('000')
  await dialog.getByRole('button', { name: 'Turn on' }).click()
  await expect(dialog.getByRole('alert')).toContainText('This code is wrong')
  // The one before, as each works once. Not right before it's two ago.
  const left = 30_000 - (Date.now() % 30_000)
  if (left < 4000) await page.waitForTimeout(left)
  await dialog.getByLabel('Code').fill(totp(secret, -1))
  await dialog.getByRole('button', { name: 'Turn on' }).click()
  await expect(page.getByText('10 backup codes left')).toBeVisible()

  const phone = await newPerson(browser, app.url)
  const other = phone.page
  await other.goto(app.url)
  await other.getByLabel('Email').fill('anna@example.com')
  await other.getByLabel('Password').fill(PASSWORD)
  await other.getByRole('button', { name: 'Sign in' }).click()
  await expect(other.getByRole('heading', { name: 'Enter your code' })).toBeVisible()
  await other.getByLabel('Code').fill('12345')
  await other.getByRole('button', { name: 'Sign in' }).click()
  await expect(other.getByRole('alert')).toContainText('This code is wrong')
  await other.getByLabel('Code').fill(totp(secret))
  await other.getByRole('button', { name: 'Sign in' }).click()
  await expect(other.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await other.context().close()

  const lost = await newPerson(browser, app.url)
  await lost.page.goto(app.url)
  await lost.page.getByLabel('Email').fill('anna@example.com')
  await lost.page.getByLabel('Password').fill(PASSWORD)
  await lost.page.getByRole('button', { name: 'Sign in' }).click()
  await lost.page.getByRole('button', { name: 'Use a backup code' }).click()
  await lost.page.getByLabel('Backup code').fill(codes[0])
  await lost.page.getByRole('button', { name: 'Sign in' }).click()
  await expect(lost.page.getByText('You have 9 backup codes left')).toBeVisible()
  await expect(lost.page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await lost.page.context().close()

  // New codes, and turning it off.
  await page.getByRole('button', { name: 'New backup codes' }).click()
  await dialog.getByLabel('Your password, to confirm').fill(PASSWORD)
  await dialog.getByLabel('Code from your app').fill(codes[1])
  await dialog.getByRole('button', { name: 'Create new codes' }).click()
  const [renewed] = (await dialog.getByLabel('Backup codes').inputValue()).split(/\s+/)
  await dialog.getByLabel('I saved these codes').check()
  await dialog.getByRole('button', { name: 'Done' }).click()
  await page.getByRole('button', { name: 'Turn off' }).click()
  await dialog.getByLabel('Your password, to confirm').fill(PASSWORD)
  await dialog.getByLabel('Code from your app').fill(renewed)
  await dialog.getByRole('button', { name: 'Turn off' }).click()
  await expect(page.getByRole('button', { name: 'Set up' })).toBeVisible()
})

test('nothing changes until the setup is finished', async ({ app }) => {
  await setUp(app)
  await app.dialog.getByRole('button', { name: 'Close' }).click()
  await expect(app.page.getByRole('button', { name: 'Set up' })).toBeVisible()
  expect((await app.state()).user.two_step).toBe(false)
})

test('an administrator turns it off for someone who lost their phone', async ({ app, browser }) => {
  const { token } = await app.api('POST', '/invites')
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`).catch(() => {})
  await expect.poll(async () => (await ben.state()).user.name).toBe('Ben')
  const { secret } = await ben.api('POST', '/me/two-step', { password: PASSWORD })
  await ben.api('PUT', '/me/two-step', { code: totp(secret, -1) })
  const user = (await ben.state()).user.id

  // A link to choose a new password asks for a code as well.
  const reset = await app.api('POST', `/admin/users/${user}/reset`)
  const lost = await newPerson(browser, app.url)
  await lost.page.goto(`${app.url}/reset/${reset.token}`)
  await expect(lost.page.getByLabel('Code from your authenticator app')).toBeVisible()
  await lost.page.context().close()

  await app.open('/admin/people', 'Administration')
  await app.page.getByRole('button', { name: 'Actions for Ben' }).click()
  await app.page.getByRole('button', { name: 'Turn off two-step sign-in…' }).click()
  await app.dialog.getByRole('button', { name: 'Turn off' }).click()
  await expect(app.page.getByText('Ben can sign in with only a password now')).toBeVisible()
  expect((await ben.state()).user.two_step).toBe(false)
  await ben.page.context().close()
})
