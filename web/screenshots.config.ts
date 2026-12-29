import { defineConfig, devices } from '@playwright/test'

// Makes the pictures in docs/, see screenshots/docs.spec.ts.
export default defineConfig({
  testDir: 'screenshots',
  // They share a server.
  workers: 1,
  reporter: 'list',
  timeout: 45_000,
  use: { ...devices['Desktop Chrome'], actionTimeout: 6_000, viewport: { width: 1280, height: 800 }, locale: 'en-US', reducedMotion: 'reduce' },
})
