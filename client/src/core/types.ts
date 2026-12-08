export const errorCodes = [
  'ValidationError', 'ParseError', 'CameraError', 'InternalError', 'NetworkError', 'Unknown',
] as const
export const severities = ['info', 'warning', 'error', 'critical'] as const
export const connectionStates = ['unknown', 'online', 'connecting', 'reconnecting', 'offline'] as const

export interface ApiError {
  key: string
  code: typeof errorCodes[number]
  severity: typeof severities[number]
  args: string[]
  request_id?: string
}

export type DispatchResponse<T> = { ok: true; data: T } | { ok: false; error: ApiError }

export interface Camera {
  id: string
  name: string
  connection: typeof connectionStates[number]
  capabilities: { live_video: boolean }
  synthetic_preview?: boolean
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

export function isMember<T>(members: readonly T[], value: unknown): value is T {
  return members.some(member => member === value)
}

const uuid = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i

export function isApiError(value: unknown): value is ApiError {
  return isRecord(value)
    && typeof value.key === 'string'
    && isMember(errorCodes, value.code)
    && isMember(severities, value.severity)
    && Array.isArray(value.args)
    && value.args.every(arg => typeof arg === 'string')
    && (value.request_id === undefined || (typeof value.request_id === 'string' && uuid.test(value.request_id)))
}

export function isCamera(value: unknown): value is Camera {
  return isRecord(value)
    && typeof value.id === 'string' && uuid.test(value.id)
    && typeof value.name === 'string'
    && isMember(connectionStates, value.connection)
    && isRecord(value.capabilities)
    && typeof value.capabilities.live_video === 'boolean'
    && (value.synthetic_preview === undefined || typeof value.synthetic_preview === 'boolean')
}
