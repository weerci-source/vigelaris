import { isApiError, isRecord, type ApiError } from './types.js'

export const bundledDesktop = typeof location !== 'undefined'
  && (location.protocol === 'tauri:' || location.hostname === 'tauri.localhost')
export const serverOrigin = bundledDesktop ? 'http://127.0.0.1:4318' : 'http://127.0.0.1:4317'
const baseUrl = `${serverOrigin}/api/v1`

export class ApiCallError extends Error {
  constructor(public readonly api: ApiError, public readonly status?: number) {
    super(api.key)
    this.name = 'ApiCallError'
  }
}

export function toApiError(error: unknown): ApiError {
  return error instanceof ApiCallError ? error.api : {
    key: 'client_internal_error', code: 'InternalError', severity: 'critical', args: [],
  }
}

function transportError(key: string, code: ApiError['code'], status?: number): ApiCallError {
  return new ApiCallError({ key, code, severity: 'error', args: [] }, status)
}

export async function dispatch<T>(
  route: string,
  isData: (value: unknown) => value is T,
  options: RequestInit & { timeoutMs?: number } = {},
): Promise<T> {
  const controller = new AbortController()
  const { signal } = controller
  const callerSignal = options.signal
  const abort = () => controller.abort()
  let timedOut = false

  if (callerSignal?.aborted) abort()
  else callerSignal?.addEventListener('abort', abort, { once: true })

  const timer = setTimeout(() => {
    timedOut = !signal.aborted
    abort()
  }, options.timeoutMs ?? 8000)

  let response: Response | undefined
  let body: unknown
  try {
    const { timeoutMs, ...request } = options
    void timeoutMs
    response = await fetch(`${baseUrl}${route}`, {
      ...request,
      signal,
      credentials: 'omit',
      redirect: 'error',
    })
    body = await response.json()
  } catch {
    if (signal.aborted) {
      const key = timedOut ? 'client_timeout' : 'client_aborted'
      throw transportError(key, 'NetworkError', response?.status)
    }
    if (response) {
      throw transportError('client_malformed_response', 'ParseError', response.status)
    }
    throw transportError('client_network_error', 'NetworkError')
  } finally {
    clearTimeout(timer)
    callerSignal?.removeEventListener('abort', abort)
  }

  if (isRecord(body)) {
    if (response.ok && body.ok === true && isData(body.data)) return body.data
    if (!response.ok && body.ok === false && isApiError(body.error)) {
      throw new ApiCallError(body.error, response.status)
    }
  }
  throw transportError('client_malformed_response', 'ParseError', response.status)
}
