import { expect, newPerson, PASSWORD, test } from './app'

test('helps someone new to get started, until they hide it', async ({ app, browser }) => {
  const { page } = app
  const steps = page.getByRole('region', { name: 'A good place to start' })
  await expect(steps.getByRole('listitem')).toHaveCount(5)
  await steps.getByRole('button', { name: /bigger plan/ }).click()
  await app.dialog.getByLabel('Name').fill('Garden')
  await app.dialog.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('heading', { name: 'Garden', level: 1 })).toBeVisible()
  await page.getByRole('link', { name: 'Today' }).click()
  await expect(steps.getByRole('button', { name: /bigger plan.*, done/ })).toBeVisible()

  // Stays with the first task for today, and remembers it when that is done.
  await steps.getByRole('button', { name: /Write down/ }).click()
  await app.dialog.getByLabel('Task name').fill('Mow the lawn')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Escape')
  await expect(app.row('Mow the lawn')).toBeVisible()
  await expect(steps.getByRole('button', { name: /Write down.*, done/ })).toBeVisible()
  await page.getByLabel('Complete Mow the lawn').click()
  await expect(page.getByText('You’re done for today')).toBeVisible()
  await page.reload()
  await expect(page.getByText('You’re done for today')).toBeVisible()
  await expect(steps.getByRole('button', { name: /Write down.*, done/ })).toBeVisible()

  // Someone who isn't an administrator can't invite. Hiding it counts on every device.
  const { token } = await app.api('POST', '/invites')
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`)
  const his = ben.page.getByRole('region', { name: 'A good place to start' })
  await expect(his.getByRole('listitem')).toHaveCount(3)
  await his.getByRole('button', { name: 'Hide these steps' }).click()
  await expect(his).toHaveCount(0)
  await expect(ben.page.getByText('You’re done for today')).toBeVisible()
  await ben.saved((state) => state.user.settings.started).toBe(true)
  await ben.page.context().close()
})

test('tells what to do with an invite that does not work', async ({ app, browser }) => {
  const { page } = app
  await app.open('/invite/nope', 'Invite')
  await expect(page.getByText('Ask whoever sent it for a new one.')).toBeVisible()
  await page.getByRole('link', { name: 'Go to your tasks' }).click()
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()

  const visitor = await newPerson(browser, app.url)
  await visitor.page.goto(`${app.url}/invite/nope`)
  await expect(visitor.page.getByRole('alert')).toContainText('already used or has expired')
  await expect(visitor.page.getByText('Ask whoever sent it for a new one.')).toBeVisible()
  // Works without touching the mouse, also after a mistake.
  await expect(visitor.page.getByLabel('Email')).toBeFocused()
  await visitor.page.keyboard.type('anna@example.com')
  await visitor.page.keyboard.press('Tab')
  await visitor.page.keyboard.type('not this one')
  await visitor.page.keyboard.press('Enter')
  await expect(visitor.page.getByRole('alert')).not.toContainText('expired')
  await expect(visitor.page.getByLabel('Password')).toBeFocused()
  await visitor.page.keyboard.type(PASSWORD)
  await visitor.page.keyboard.press('Enter')
  await expect(visitor.page.getByLabel('Password')).toHaveCount(0)
  await visitor.page.context().close()
})

test('joins a project with an account, once asked', async ({ app, browser }) => {
  const { token } = await app.api('POST', '/invites')
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`)
  const { id } = await app.api('POST', '/projects', { name: 'House move', color: 'teal', layout: 'list' })
  const invite = await app.api('POST', `/projects/${id}/invites`)
  await ben.open(`/invite/${invite.token}`, 'Invite')
  await expect(ben.page.getByRole('heading', { name: 'Anna invited you to House move' })).toBeVisible()
  await ben.page.getByRole('button', { name: 'Join project' }).click()
  await expect(ben.page.getByRole('heading', { name: 'House move', level: 1 })).toBeVisible()
  await ben.page.context().close()
})

test('settings and administration fit on a phone', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 390, height: 780 })
  for (const [path, heading, tab] of [['/settings/api', 'Settings', 'API'], ['/admin/log', 'Administration', 'Audit log'], ['/admin/people', 'Administration', 'People']]) {
    await app.open(path, heading)
    await expect(page.getByRole('navigation', { name: heading }).getByRole('link', { name: tab, exact: true })).toBeInViewport({ ratio: 0.9 })
  }
  // Nothing sticks out or lies on top of something else.
  const heading = (await page.getByRole('heading', { name: /^Accounts/ }).boundingBox())!
  const button = (await page.getByRole('button', { name: 'Invite someone' }).boundingBox())!
  expect(button.x + button.width).toBeLessThanOrEqual(390)
  expect(button.y).toBeGreaterThanOrEqual(heading.y + heading.height)
})
