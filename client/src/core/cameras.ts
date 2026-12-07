import { dispatch } from './transport.js'
import { isCamera, type Camera } from './types.js'

export function listCameras(signal?: AbortSignal) {
  return dispatch('/cameras', (data): data is Camera[] => Array.isArray(data) && data.every(isCamera), { signal })
}

export function addCamera(name: string) {
  return dispatch('/cameras', isCamera, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name }),
  })
}

export function removeCamera(id: string) {
  return dispatch(`/cameras/${encodeURIComponent(id)}`, (data): data is null => data === null, {
    method: 'DELETE',
  })
}
