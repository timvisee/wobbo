import { day, expect, test } from './app'

for (const colorScheme of ['light', 'dark'] as const) {
  test(`text can be read in every accent, ${colorScheme}`, async ({ app }) => {
    const { page } = app
    await page.emulateMedia({ colorScheme })
    await app.open('/today', 'Today')
    const unreadable = await page.evaluate(() => {
      const pixel = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true })!
      const box = document.body.appendChild(document.createElement('div'))
      const luminance = (color: string) => {
        box.style.backgroundColor = color
        pixel.fillStyle = getComputedStyle(box).backgroundColor
        pixel.fillRect(0, 0, 1, 1)
        const [r, g, b] = [...pixel.getImageData(0, 0, 1, 1).data].map((part) => (part / 255 <= 0.04045 ? part / 255 / 12.92 : ((part / 255 + 0.055) / 1.055) ** 2.4))
        return 0.2126 * r + 0.7152 * g + 0.0722 * b
      }
      const problems: string[] = []
      const check = (name: string, a: string, b: string) => {
        const [x, y] = [luminance(a), luminance(b)]
        const contrast = (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
        // Leaves a bit for how colors are rounded.
        if (contrast < 4.45) problems.push(`${name}: ${a} on ${b} is ${contrast.toFixed(2)}`)
      }
      for (const accent of ['green', 'apricot', 'blue', 'violet', 'rose', 'amber', 'slate']) {
        document.documentElement.dataset.accent = accent
        // Without a tint, and with those that a project can have.
        for (const hue of ['', '23', '53', '88', '143', '184', '255', '298', '348']) {
          if (hue) box.dataset.tint = hue
          else delete box.dataset.tint
          box.style.setProperty('--look-hue', hue)
          box.style.setProperty('--look-tint', '1')
          for (const text of ['text', 'muted', 'accent', 'danger', 'today', 'soon']) {
            for (const under of ['bg', 'bg-side', 'bg-raised', 'bg-hover', 'bg-row', 'bg-column', 'accent-soft']) check(`${accent} ${hue}`, `var(--${text})`, `var(--${under})`)
          }
          check(accent, 'var(--on-accent)', 'var(--fill)')
        }
      }
      return problems
    })
    expect(unreadable).toEqual([])
  })
}

test('controls look the same in every browser, and still work', async ({ app }) => {
  const { page } = app
  await app.open('/settings', 'Settings')
  const start = page.getByRole('combobox', { name: 'Start page' })
  await expect(start).toHaveCSS('appearance', 'none')
  await start.selectOption('upcoming')
  await app.saved(({ user }) => user.settings.home).toBe('upcoming')

  // Something that is on or off is a switch, which also works with the keyboard.
  const looks = page.getByRole('checkbox', { name: /Show the look of projects/ })
  await expect(looks).toBeChecked()
  expect((await looks.boundingBox())!.width).toBeGreaterThan(30)
  await looks.focus()
  await page.keyboard.press('Space')
  await expect(looks).not.toBeChecked()
  await app.saved(({ user }) => user.settings.looks).toBe(false)
  await page.getByText('Show the look of projects').click()
  await expect(looks).toBeChecked()
})

test('dialogs are in the middle of the page next to the sidebar', async ({ app }) => {
  const { page, dialog } = app
  await page.setViewportSize({ width: 1400, height: 800 })
  await app.open('/today', 'Today')
  const middle = async (selector: string) => {
    const box = (await page.locator(selector).boundingBox())!
    return box.x + box.width / 2
  }
  const isCentered = async () => {
    await page.keyboard.press('q')
    await expect(dialog).toBeVisible()
    expect(Math.abs(await middle('dialog') - await middle('main'))).toBeLessThan(1)
  }
  await isCentered()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Hide sidebar' }).click()
  await isCentered()
  expect(Math.abs(await middle('dialog') - 700)).toBeLessThan(1)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Show sidebar' }).click()

  // Without room for that, it stays on the screen.
  await page.setViewportSize({ width: 800, height: 800 })
  await page.keyboard.press('q')
  await expect(dialog).toBeVisible()
  const { x, width } = (await dialog.boundingBox())!
  expect(x).toBeGreaterThan(100)
  expect(x + width).toBeLessThanOrEqual(792)
})

test('the calendar of the past year fits, with the days next to their row', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('Done')
  await app.api('POST', `/tasks/${id}/complete`, { today: await day(app, 0) })
  await page.setViewportSize({ width: 1400, height: 900 })
  await app.open('/statistics', 'Statistics')
  const chart = page.getByRole('img', { name: /in the past year/ })
  await expect(chart).toBeVisible()
  const { tooHigh, off } = await chart.evaluate((element) => {
    const middle = (part: Element) => part.getBoundingClientRect().y + part.getBoundingClientRect().height / 2
    const names = element.querySelectorAll('.names span')
    const days = element.querySelectorAll('.week:nth-child(5) i')
    const around = element.parentElement!
    return { tooHigh: around.scrollHeight - around.clientHeight, off: [...names].map((name, row) => Math.abs(middle(name) - middle(days[row]))) }
  })
  expect(tooHigh).toBe(0)
  expect(off).toHaveLength(7)
  expect(Math.max(...off)).toBeLessThan(1)
})
