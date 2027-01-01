import { defineConfig, devices } from '@playwright/test'

// Build the app and the server first, see the README. Each test starts its own
// server, so all of them can run at the same time.
export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  workers: process.env.CI ? 2 : 6,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  timeout: 45_000,
  expect: { timeout: 6_000 },
  use: { actionTimeout: 6_000, viewport: { width: 1200, height: 800 }, locale: 'en-US', timezoneId: 'Europe/Amsterdam', screenshot: 'only-on-failure', trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1200, height: 800 } } },
    { name: 'firefox', use: { ...devices['Desktop Firefox'], viewport: { width: 1200, height: 800 },
      // Its own search opens with `/` otherwise, which moves the focus to what it finds.
      launchOptions: { firefoxUserPrefs: { 'accessibility.typeaheadfind.manual': false } } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1200, height: 800 } } },
  ],
})
