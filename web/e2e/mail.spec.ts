import { createServer } from 'node:net'
import { expect, newPerson, startServer, test } from './app'

/** Accepts all mail, and remembers it. */
async function mailServer() {
  const inbox: string[] = []
  const server = createServer((socket) => {
    let text = '', reading = false
    socket.on('error', () => {})
    socket.write('220 test\r\n')
    socket.on('data', (data) => {
      text += data
      for (;;) {
        const end = text.indexOf(reading ? '\r\n.\r\n' : '\r\n')
        if (end < 0) return
        const part = text.slice(0, end)
        text = text.slice(end + (reading ? 5 : 2))
        if (reading) inbox.push(part.replaceAll('=\r\n', ''))
        reading = !reading && part === 'DATA'
        socket.write(reading ? '354 go on\r\n' : '250 ok\r\n')
      }
    })
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  return { inbox, port: `${(server.address() as { port: number }).port}`, stop: () => server.close() }
}

test('mails a link for a forgotten password, invites and tests', async ({ browser }) => {
  const mail = await mailServer()
  const server = await startServer({ WOBBO_SMTP_HOST: '127.0.0.1', WOBBO_SMTP_PORT: mail.port, WOBBO_SMTP_SECURITY: 'none', WOBBO_SMTP_FROM: 'Tasks <todo@example.com>' })
  const anna = await newPerson(browser, server.url)
  await anna.signUp()
  await anna.page.goto(server.url + '/admin/maintenance')
  await anna.page.getByRole('button', { name: 'Send a test' }).click()
  await expect(anna.page.getByText('Sent a test to anna@example.com')).toBeVisible()
  await anna.page.goto(server.url + '/admin/people')
  await anna.page.getByRole('button', { name: /invite/i }).first().click()
  await anna.page.getByLabel('Send it by email').fill('ben@example.com')
  await anna.page.getByRole('button', { name: 'Create and send link' }).click()
  await expect(anna.page.getByText('Sent to ben@example.com')).toBeVisible()
  expect(mail.inbox).toHaveLength(2)

  const { page } = await newPerson(browser, server.url)
  await page.goto(server.url)
  await page.getByRole('button', { name: 'Forgot your password?' }).click()
  await page.getByLabel('Email').fill('anna@example.com')
  await page.getByRole('button', { name: 'Send link' }).click()
  await expect(page.getByText('a link to choose a new password is on its way')).toBeVisible()
  await expect.poll(() => mail.inbox.length).toBe(3)
  await page.goto(mail.inbox[2].match(/http:\/\/localhost:\d+\/reset\/[0-9a-f]+/)![0])
  await page.getByLabel('New password').fill('a better horse')
  await page.getByRole('button', { name: 'Save password' }).click()
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await server.stop()
  mail.stop()
})

test('sends reminders by email to who wants that', async ({ browser }) => {
  const mail = await mailServer()
  const server = await startServer({ WOBBO_SMTP_HOST: '127.0.0.1', WOBBO_SMTP_PORT: mail.port, WOBBO_SMTP_SECURITY: 'none', WOBBO_SMTP_FROM: 'Tasks <todo@example.com>' })
  const anna = await newPerson(browser, server.url)
  await anna.signUp()
  const { page } = anna
  await page.goto(server.url + '/settings')
  const choice = page.getByRole('checkbox', { name: 'By email' })
  await expect(page.getByText('To anna@example.com')).toBeVisible()
  await expect(page.getByText('Tell me when')).toHaveCount(0)
  await choice.check()
  await expect(page.getByRole('checkbox', { name: 'A task is due' })).toBeChecked()
  await page.reload()
  await expect(choice).toBeChecked()
  await choice.uncheck()
  await expect(page.getByText('Tell me when')).toHaveCount(0)
  await server.stop()
  mail.stop()
})

test('confirms addresses with a link', async ({ browser }) => {
  const mail = await mailServer()
  const server = await startServer({ WOBBO_VERIFY_EMAIL: 'true', WOBBO_OPEN_SIGNUP: 'true', WOBBO_SMTP_HOST: '127.0.0.1', WOBBO_SMTP_PORT: mail.port, WOBBO_SMTP_SECURITY: 'none', WOBBO_SMTP_FROM: 'Tasks <todo@example.com>' })
  const linkIn = async (count: number) => {
    await expect.poll(() => mail.inbox.length).toBe(count)
    return mail.inbox[count - 1].match(/http:\/\/localhost:\d+\/confirm\/[0-9a-f]+/)![0]
  }
  const anna = await newPerson(browser, server.url)
  await anna.signUp()
  expect(mail.inbox).toHaveLength(0)

  const ben = await newPerson(browser, server.url)
  const { page } = ben
  await page.goto(server.url)
  await page.getByRole('button', { name: 'Create an account' }).click()
  await expect(page.getByLabel('Password')).toHaveCount(0)
  await page.getByLabel('Name').fill('Ben')
  await page.getByLabel('Email').fill('ben@example.com')
  await page.getByRole('button', { name: 'Send me a link' }).click()
  await expect(page.getByRole('heading', { name: 'Check your email' })).toBeVisible()
  await page.screenshot({ path: 'test-results/confirm-sent.png' })
  const link = await linkIn(1)
  await page.goto(link)
  await expect(page.getByText('Hi Ben!')).toBeVisible()
  await page.screenshot({ path: 'test-results/confirm-new.png' })
  await page.getByLabel('Password').fill('a better horse')
  await page.getByRole('button', { name: 'Create account' }).click()
  await expect(page.getByLabel('Password')).toHaveCount(0)
  await expect.poll(async () => (await ben.state()).user.email).toBe('ben@example.com')
  await page.goto(link)
  await expect(page.getByRole('heading', { name: 'This link no longer works' })).toBeVisible()
  await page.screenshot({ path: 'test-results/confirm-gone.png' })
  await page.getByRole('link', { name: 'Go to your tasks' }).click()

  // Another address.
  await page.goto(server.url + '/settings/account')
  await page.getByLabel('Email address').fill('benjamin@example.com')
  await page.getByLabel('Your password, to confirm').fill('a better horse')
  await page.getByRole('button', { name: 'Save email address' }).click()
  await expect(page.getByText('Open the link that we sent to benjamin@example.com')).toBeVisible()
  await expect(page.getByLabel('Email address')).toHaveValue('ben@example.com')
  await page.goto(await linkIn(2))
  await expect(page.getByText('Use benjamin@example.com for the account of Ben?')).toBeVisible()
  await page.getByRole('button', { name: 'Use this address' }).click()
  await expect(page.getByText('Your email address is benjamin@example.com now')).toBeVisible()
  await expect(page.getByLabel('Email address')).toHaveValue('benjamin@example.com')

  await anna.page.goto(server.url + '/admin/settings')
  await expect(anna.page.getByRole('checkbox', { name: 'Confirm email addresses' })).toBeChecked()
  await server.stop()
  mail.stop()
})
