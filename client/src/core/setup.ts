import { dispatch } from './transport.js'
import { isRecord } from './types.js'

export interface CameraProfile {
  id: string
  name: string
  stream: string
  board_id: string | null
}

export interface Board {
  id: string
  name: string
}

export interface DesktopSettings {
  gateway_port: number
  jpeg: boolean
  cameras: CameraProfile[]
  boards: Board[]
}

function isBoard(value: unknown): value is Board {
  return isRecord(value) && typeof value.id === 'string' && typeof value.name === 'string'
}

export function isProfile(value: unknown): value is CameraProfile {
  return isRecord(value) && typeof value.id === 'string'
    && typeof value.name === 'string' && typeof value.stream === 'string'
    && (value.board_id === null || typeof value.board_id === 'string')
}

function isSettings(value: unknown): value is DesktopSettings {
  return isRecord(value) && typeof value.gateway_port === 'number' && typeof value.jpeg === 'boolean'
    && Array.isArray(value.cameras) && value.cameras.every(isProfile)
    && Array.isArray(value.boards) && value.boards.every(isBoard)
}

const isEmpty = (value: unknown): value is null => value === null

export function getSetup(signal?: AbortSignal) {
  return dispatch('/setup', isSettings, { signal })
}

export function loadStreams(signal?: AbortSignal) {
  return dispatch('/setup/streams', (value): value is string[] =>
    Array.isArray(value) && value.every(item => typeof item === 'string'), { signal, timeoutMs: 12000 })
}

export function importStreams(signal?: AbortSignal) {
  return dispatch('/setup/streams/import', (value): value is CameraProfile[] =>
    Array.isArray(value) && value.every(isProfile), { method: 'POST', signal, timeoutMs: 12000 })
}

export function saveGateway(port: number) {
  return dispatch('/setup', isEmpty, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ gateway_port: port }),
  })
}

export function saveProfile(name: string, stream: string, id?: string) {
  const suffix = id ? `/${encodeURIComponent(id)}` : ''
  return dispatch(`/setup/cameras${suffix}`, isProfile, {
    method: id ? 'PUT' : 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name, stream }),
  })
}

export function removeProfile(id: string) {
  return dispatch(`/setup/cameras/${encodeURIComponent(id)}`, isEmpty, { method: 'DELETE' })
}

export function checkProfile(id: string, signal?: AbortSignal) {
  return dispatch(`/setup/cameras/${encodeURIComponent(id)}/check`, isEmpty, {
    method: 'POST', signal, timeoutMs: 20000,
  })
}

export function saveBoard(name: string, id?: string) {
  return dispatch(id ? `/setup/boards/${encodeURIComponent(id)}` : '/setup/boards', isBoard, {
    method: id ? 'PUT' : 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name }),
  })
}

export function placeCamera(id: string, boardId: string | null) {
  return dispatch(`/setup/cameras/${encodeURIComponent(id)}/board`, isProfile, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ board_id: boardId }),
  })
}
