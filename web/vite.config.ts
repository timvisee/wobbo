import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [svelte()],
  test: { include: ['src/**/*.test.ts'] },
  // People without an account get a page of their own, see src/shared
  // and src/wall.
  build: { rolldownOptions: { input: ['index.html', 'shared.html', 'wall.html'] } },
  // Run the server on port 8080 while developing.
  server: { proxy: { '/api': 'http://localhost:8080' } },
})
