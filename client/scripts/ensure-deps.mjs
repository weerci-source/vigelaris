import { createHash } from 'node:crypto'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'

const lockHash = createHash('sha256').update(readFileSync('package-lock.json')).digest('hex')
const marker = 'node_modules/.vigelaris-lock'
const installed = existsSync(marker) && readFileSync(marker, 'utf8') === lockHash
  && existsSync('node_modules/vite/package.json')
  && existsSync('node_modules/@tauri-apps/api/package.json')

if (!installed) {
  const result = spawnSync(process.execPath, [process.env.npm_execpath, 'ci', '--no-audit', '--no-fund'], {
    stdio: 'inherit',
  })
  if (result.error) throw result.error
  if (result.status !== 0) process.exit(result.status ?? 1)
  writeFileSync(marker, lockHash)
}
