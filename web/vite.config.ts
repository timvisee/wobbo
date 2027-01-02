import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { brotliCompressSync, gzipSync } from 'node:zlib'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import type { Plugin } from 'vite'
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

/**
 * Mentions the parts of the app that are loaded later in its page. The service
 * worker keeps these, so that they are there without a connection and after an
 * upgrade of the server. See main.ts for when there is none.
 */
const parts: Plugin = {
  name: 'parts',
  transformIndexHtml: {
    order: 'post',
    handler(html, { bundle, chunk }) {
      if (!bundle || chunk?.name !== 'index') return
      const files = new Set<string>()
      const seen = new Set<string>()
      const visit = (name: string) => {
        const part = bundle[name]
        if (seen.has(name) || part?.type !== 'chunk') return
        seen.add(name)
        for (const file of [name, ...(part.viteMetadata?.importedCss ?? [])]) files.add(file)
        for (const other of [...part.imports, ...part.dynamicImports]) visit(other)
      }
      visit(chunk.fileName)
      return [...files].filter((file) => !html.includes(`/${file}"`)).map((file) => ({ tag: 'link', attrs: { rel: 'part', href: `/${file}` }, injectTo: 'head' as const }))
    },
  },
}

/** Adds small versions of the files, better than there is time for while someone waits. See src/assets.rs. */
const compressed: Plugin = {
  name: 'compressed',
  apply: 'build',
  closeBundle() {
    for (const name of readdirSync('dist', { recursive: true, encoding: 'utf8' })) {
      // The server adds something to pages.
      if (!/\.(js|css|svg|webmanifest)$/.test(name)) continue
      const file = join('dist', name)
      const content = readFileSync(file)
      if (content.length < 1000) continue
      writeFileSync(`${file}.br`, brotliCompressSync(content))
      writeFileSync(`${file}.gz`, gzipSync(content, { level: 9 }))
    }
  },
}

export default defineConfig({
  plugins: [svelte(), parts, compressed],
  css: { postcss: { plugins: [scalable] } },
  test: { include: ['src/**/*.test.ts'] },
  // People without an account get a page of their own, see src/shared
  // and src/wall.
  // Fonts have to be files, as our security policy doesn't allow others.
  build: { assetsInlineLimit: (path) => (path.endsWith('.woff2') ? false : undefined), rolldownOptions: { input: ['index.html', 'shared.html', 'wall.html'] } },
  // Run the server on port 8080 while developing.
  server: { proxy: { '/api': 'http://localhost:8080' } },
})
