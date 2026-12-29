import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'

/** Lets the text size and corners from the settings apply to all sizes in our styles. */
const scalable = {
  postcssPlugin: 'scalable',
  Declaration(rule: { prop: string; value: string; important?: boolean }) {
    const scale = (name: string) => (_: string, size: string) => `calc(${size}px * var(${name}, 1))`
    if (rule.value.includes('var(') && rule.value.includes('calc(')) return
    if (/^font(-size)?$/.test(rule.prop) && !rule.important) rule.value = rule.value.replace(/^([\d.]+)px/, scale('--text-size'))
    if (rule.prop === 'border-radius') rule.value = rule.value.replace(/\b(\d+)px/g, scale('--round'))
  },
}

export default defineConfig({
  plugins: [svelte()],
  css: { postcss: { plugins: [scalable] } },
  test: { include: ['src/**/*.test.ts'] },
  // People without an account get a page of their own, see src/shared
  // and src/wall.
  // Fonts have to be files, as our security policy doesn't allow others.
  build: { assetsInlineLimit: (path) => (path.endsWith('.woff2') ? false : undefined), rolldownOptions: { input: ['index.html', 'shared.html', 'wall.html'] } },
  // Run the server on port 8080 while developing.
  server: { proxy: { '/api': 'http://localhost:8080' } },
})
