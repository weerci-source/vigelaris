import { isProfile } from './setup.js'
import { dispatch } from './transport.js'
import { isRecord } from './types.js'

export type AuthInput = { step: 'login'; username: string; password: string }
  | { step: 'verify' | 'captcha'; session: string; code: string }

export type AuthStep = { step: 'complete' }
  | { step: 'verify'; session: string; destination: string }
  | { step: 'captcha'; session: string; image: string }

export interface XiaomiAccount {
  id: string
  suffix: string
}

export interface XiaomiDevice {
  id: string
  name: string
  address: string | null
}

function isAuthStep(value: unknown): value is AuthStep {
  return isRecord(value) && (value.step === 'complete'
    || (typeof value.session === 'string'
      && ((value.step === 'verify' && typeof value.destination === 'string')
        || (value.step === 'captcha' && typeof value.image === 'string'))))
}

function isAccounts(value: unknown): value is XiaomiAccount[] {
  return Array.isArray(value) && value.every(account =>
    isRecord(account) && typeof account.id === 'string' && typeof account.suffix === 'string')
}

function isDevices(value: unknown): value is XiaomiDevice[] {
  return Array.isArray(value) && value.every(device =>
    isRecord(device) && typeof device.id === 'string' && typeof device.name === 'string'
      && (device.address === null || typeof device.address === 'string'))
}

function post(body: AuthInput | { account: string; region: string } | { device: string }, signal: AbortSignal, timeoutMs = 60000) {
  return {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    signal,
    timeoutMs,
  }
}

export function authenticate(input: AuthInput, signal: AbortSignal) {
  return dispatch('/setup/xiaomi/auth', isAuthStep, post(input, signal))
}

export function xiaomiAccounts(signal: AbortSignal) {
  return dispatch('/setup/xiaomi/accounts', isAccounts, { signal, timeoutMs: 60000 })
}

export function xiaomiCatalog(account: string, region: string, signal: AbortSignal) {
  return dispatch('/setup/xiaomi/catalog', isDevices, post({ account, region }, signal))
}

export function importXiaomiDevice(device: string, signal: AbortSignal) {
  return dispatch('/setup/xiaomi/import', isProfile, post({ device }, signal, 170000))
}
