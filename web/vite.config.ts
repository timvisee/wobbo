import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  // Run the server on port 8080 while developing.
  server: { proxy: { '/api': 'http://localhost:8080' } },
})
