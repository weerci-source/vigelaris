import { dispatch, serverOrigin } from './transport.js'
import { isRecord } from './types.js'

export const maxPreviewRetries = 3

export async function requestPreview(id: string, signal: AbortSignal): Promise<string> {
  const segment = encodeURIComponent(id)
  await dispatch(`/cameras/${segment}/preview`, isSyntheticPreview, { signal })
  return `${serverOrigin}/media/v1/preview/${segment}`
}

function isSyntheticPreview(value: unknown): value is { kind: 'synthetic_mp4' } {
  return isRecord(value) && value.kind === 'synthetic_mp4'
}

export function previewRetryDelay(retry: number): number {
  const delay = 500 * 2 ** (retry - 1)
  return Math.round(delay * (1 + Math.random() / 4))
}
