import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [svelte()],
  test: { include: ['src/**/*.test.ts'] },
  // Run the server on port 8080 while developing.
  server: { proxy: { '/api': 'http://localhost:8080' } },
})
