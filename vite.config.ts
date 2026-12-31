import { createHash } from 'node:crypto'
import { fileURLToPath } from 'node:url'
import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'
import tauriConfig from './tsconfig.json'
import arkWebConfig from './tsconfig.openharmony.json'

const host = process.env.TAURI_DEV_HOST

// ArkWeb loads one packaged rawfile. Avoid file-origin module requests and
// allow only the exact script generated for this build.
function arkWebPage(): Plugin {
  return {
    name: 'hw-share-arkweb-page',
    apply: 'build',
    transformIndexHtml: { order: 'pre', handler: html => html.replace(/<link rel="icon"[^>]*>/, '') },
    generateBundle: {
      order: 'post',
      handler(_, bundle) {
        const page = bundle['index.html']
        const parts = Object.values(bundle)
        const entry = parts.find(file => file.type === 'chunk')
        const css = parts.find(file => file.fileName.endsWith('.css'))
        if (page?.type !== 'asset' || typeof page.source !== 'string' || entry?.type !== 'chunk' ||
            css?.type !== 'asset' || !entry.isEntry || parts.length !== 3 ||
            !page.source.includes(entry.fileName) || !page.source.includes(css.fileName)) {
          this.error('OpenHarmony requires one HTML entry, one script and one stylesheet with inlined assets.')
        }
        if (entry.moduleIds.some(id => /\/(?:@tauri-apps\/api\/|generated\/tauri\.ts$)/.test(id.replaceAll('\\', '/')))) {
          this.error('The ArkWeb page must not load the Tauri runtime.')
        }
        const script = entry.code.replace(/\r\n?/g, '\n').replace(/<\/script/gi, '<\\/script')
        const digest = createHash('sha256').update(script).digest('base64')
        const policy = `default-src 'none'; script-src 'sha256-${digest}'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'`
        page.source = page.source
          .replace(/<script[^>]* src="[^"]+"><\/script>/, '')
          .replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${css.source}</style>`)
          .replace('<head>', `<head><meta http-equiv="Content-Security-Policy" content="${policy}">`)
          .replace('</body>', () => `<script>${script}</script></body>`)
        delete bundle[entry.fileName]
        delete bundle[css.fileName]
      },
    },
  }
}

export default defineConfig(({ mode }) => {
  const oh = mode === 'openharmony'
  const { paths } = (oh ? arkWebConfig : tauriConfig).compilerOptions
  return {
    plugins: [react(), oh && arkWebPage()],
    // Include only this host. The Tauri event helpers run at module initialization.
    resolve: {
      alias: {
        '@hw-share/host': fileURLToPath(new URL(paths['@hw-share/host'][0], import.meta.url)),
      },
    },
    base: oh ? './' : '/',
    clearScreen: false,
    server: {
      host: host || '127.0.0.1', port: 1420, strictPort: true,
      hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
      watch: { ignored: ['**/src-tauri/**', '**/src-openharmony/**', '**/target/**', '**/out/**', '**/dist/**'] },
    },
    build: {
      outDir: oh ? 'dist/openharmony' : 'dist/web',
      target: ['es2020', 'safari15'],
      sourcemap: false,
      ...(oh && {
        copyPublicDir: false,
        modulePreload: false,
        cssCodeSplit: false,
        assetsInlineLimit: () => true,
        rollupOptions: { output: { format: 'iife' as const, inlineDynamicImports: true } },
      }),
    },
  }
})
