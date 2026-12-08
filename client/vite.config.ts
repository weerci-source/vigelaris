import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

const address = { host: '127.0.0.1', port: 1420, strictPort: true }
const csp = "default-src 'none'; script-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
const api = 'http://127.0.0.1:4317'

export default defineConfig({
  plugins: [svelte()],
  server: {
    ...address,
    headers: {
      'Content-Security-Policy': `${csp}; style-src 'self' 'unsafe-inline'; media-src ${api}/media/v1/preview/; connect-src ${api} ws://127.0.0.1:1420`,
    },
  },
  preview: {
    ...address,
    headers: { 'Content-Security-Policy': `${csp}; style-src 'self'; media-src ${api}/media/v1/preview/; connect-src ${api}` },
  },
  build: { sourcemap: true, target: ['es2022', 'safari16.4'] },
})
