import { expect, newPerson, PASSWORD, test } from './app'

test('asks for a stronger password', async ({ fresh }) => {
  const { page } = fresh
  await page.goto(fresh.url)
  await page.getByLabel('Name').fill('Anna')
  await page.getByLabel('Email').fill('anna@example.com')
  const password = page.getByLabel('Password'), create = page.getByRole('button', { name: 'Create administrator account' })
  await create.click()
  await expect(page.getByText('Choose a password of at least 8 characters')).toBeVisible()
  await expect(password).toBeFocused()
  await password.fill('kiosk')
  await expect(page.getByText('add at least 3 more characters')).toBeVisible()
  await password.fill('Password1!')
  await expect(page.getByText('Too easy to guess')).toBeVisible()
  await create.click()
  await expect(create).toBeVisible()
  await password.fill(PASSWORD)
  await create.click()
  await expect(page.getByRole('heading', { name: 'Set up your server', level: 1 })).toBeVisible()
})

test('shares a project with an invite link, on a phone', async ({ app, browser, browserName }) => {
  const { page } = app
  await app.api('POST', '/projects', { name: 'House move', color: 'teal', layout: 'list' })
  await page.getByRole('link', { name: 'House move' }).click()
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await page.getByRole('button', { name: 'Create an invite link' }).click()
  await page.getByLabel('Number of uses').fill('3')
  await page.getByRole('button', { name: 'Create link' }).click()
  await expect(page.getByText('Used 0 of 3 times')).toBeVisible()
  const link = await page.getByLabel('Link', { exact: true }).inputValue()
  await page.keyboard.press('Escape')

  const bob = await newPerson(browser, app.url, { viewport: { width: 390, height: 780 }, hasTouch: true, ...(browserName === 'firefox' ? {} : { isMobile: true }) })
  await bob.page.goto(link)
  await expect(bob.page.getByText('Anna invited you to House move')).toBeVisible()
  await bob.page.getByLabel('Name').fill('Bob')
  await bob.page.getByLabel('Email').fill('bob@example.com')
  await bob.page.getByLabel('Password').fill(PASSWORD)
  await bob.page.getByRole('button', { name: 'Create account' }).click()
  await expect(bob.page.getByRole('heading', { name: 'House move' })).toBeVisible()

  // What Anna adds shows up for Bob, without reloading.
  await app.saved((state) => JSON.stringify(state.members)).toContain('Bob')
  await app.quickAdd('Rent van +bob friday')
  await expect(bob.row('Rent van')).toBeVisible()
  await bob.open('/assigned', 'Assigned to me')
  await expect(bob.row('Rent van')).toBeVisible()
  await bob.page.context().close()
})

test('opens the project of an invite after signing in', async ({ app, browser }) => {
  const { token } = await app.api('POST', '/invites')
  const bob = await newPerson(browser, app.url)
  await bob.signUp('Bob', 'bob@example.com', `/invite/${token}`)
  await expect(bob.page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await bob.page.context().close()

  const { id } = await app.api('POST', '/projects', { name: 'House move', color: 'teal', layout: 'board' })
  const invite = await app.api('POST', `/projects/${id}/invites`)
  const again = await newPerson(browser, app.url)
  await again.page.goto(`${app.url}/invite/${invite.token}`)
  await again.page.getByRole('button', { name: 'I already have an account' }).click()
  await again.signIn('bob@example.com')
  await expect(again.page.getByRole('heading', { name: 'House move', level: 1 })).toBeVisible()
  expect(new URL(again.page.url()).pathname).toBe(`/project/${id}`)
  await again.page.context().close()
})

test('invites someone from the admin page', async ({ app }) => {
  await app.page.goto(app.url + '/admin/people')
  await app.page.getByRole('button', { name: 'Invite someone' }).click()
  await app.page.getByRole('button', { name: 'Create link' }).click()
  await expect(app.page.getByText('Works once')).toBeVisible()
})

test('lists sessions, and signs them out right away', async ({ app, browser }) => {
  const { page } = app
  const other = async (userAgent: string) => {
    const person = await newPerson(browser, app.url, { userAgent })
    await person.page.goto(app.url)
    await person.signIn()
    return person
  }
  const phone = await other('Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1')
  const laptop = await other('Mozilla/5.0 (X11; Linux x86_64; rv:145.0) Gecko/20100101 Firefox/145.0')
  const tablet = await other('Mozilla/5.0 (iPad; CPU OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1')
  await app.open('/settings/account', 'Settings')
  await expect(page.getByText('This device')).toBeVisible()
  await page.getByLabel('Sign out Safari on iPhone').click()
  await expect(phone.page.getByLabel('Password')).toBeVisible()
  await expect(laptop.page.getByLabel('Password')).toHaveCount(0)
  await page.getByRole('button', { name: 'Sign out all other devices' }).click()
  await expect(laptop.page.getByLabel('Password')).toBeVisible()
  await expect(tablet.page.getByLabel('Password')).toBeVisible()
  await tablet.page.context().close()
  await phone.page.context().close()
  await laptop.page.context().close()
})

test('changes the email address and password', async ({ app }) => {
  const { page } = app
  await app.open('/settings/account', 'Settings')
  await page.getByLabel('Email address').fill('anna2@example.com')
  await page.getByLabel('Your password, to confirm').fill(PASSWORD)
  await page.getByRole('button', { name: 'Save email address' }).click()
  await expect(page.locator('.page').getByText('anna2@example.com, administrator')).toBeVisible()
  await page.getByRole('button', { name: 'Change password' }).click()
  await page.getByLabel('Current password').fill('not this one')
  await page.getByLabel('New password').fill('battery staple')
  await page.getByRole('button', { name: 'Save password' }).click()
  await expect(page.locator('main').getByRole('alert')).toHaveText('Your current password is wrong')
  await page.getByLabel('Current password').fill(PASSWORD)
  await page.getByLabel('New password').fill('battery staple')
  await page.getByRole('button', { name: 'Save password' }).click()
  await expect(page.getByText('Password saved, other devices')).toBeVisible()
  await page.getByRole('button', { name: /^Anna/ }).first().click()
  await page.getByRole('button', { name: 'Sign out', exact: true }).first().click()
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible()
  await app.signIn('anna2@example.com', 'battery staple')
})
