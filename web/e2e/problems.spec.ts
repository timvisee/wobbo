import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, newPerson, startServer, test } from './app'

test('tells administrators that a backup failed, until it works again', async ({ browser }) => {
  const dir = join(tmpdir(), `wobbo-problems-${process.pid}-${Date.now()}`)
  mkdirSync(dir)
  // A file, so that nothing can be saved in there.
  const backups = join(dir, 'backups')
  writeFileSync(backups, '')
  const server = await startServer({ WOBBO_BACKUP_DIR: backups })
  const anna = await newPerson(browser, server.url)
  await anna.signUp('Anna', 'anna@example.com')
  const { page } = anna
  const bar = page.getByText('The last backup failed')
  await expect(bar).toBeVisible({ timeout: 15_000 })
  const { token } = await anna.api('POST', '/invites')
  const ben = await newPerson(browser, server.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`)
  await expect(ben.page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await expect(ben.page.getByText('The last backup failed')).toHaveCount(0)

  await page.getByRole('link', { name: 'See what’s wrong' }).click()
  await expect(page.getByText(/The last one failed/)).toBeVisible()
  await page.screenshot({ path: test.info().outputPath('problem.png') })

  rmSync(backups)
  await page.goto(`${server.url}/admin/maintenance`)
  await page.getByRole('button', { name: /^Run now: Back/ }).first().click()
  await expect.poll(() => existsSync(backups)).toBe(true)
  await expect(bar).toHaveCount(0)
  await page.context().close()
  await ben.page.context().close()
  await server.stop()
  rmSync(dir, { recursive: true })
})
