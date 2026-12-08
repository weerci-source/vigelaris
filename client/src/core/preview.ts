import { ApiCallError, dispatch, serverOrigin } from './transport.js'
import { isApiError, isRecord } from './types.js'

export const maxPreviewRetries = 3

export async function requestPreview(id: string, signal: AbortSignal): Promise<{ url: string; mjpegUrl?: string }> {
  const segment = encodeURIComponent(id)
  const { kind, mjpeg } = await dispatch(`/cameras/${segment}/preview`, isPreview, { signal })
  if (kind === 'synthetic_mp4') return { url: `${serverOrigin}/media/v1/preview/${segment}` }
  return {
    url: livePreviewUrl(segment),
    ...(mjpeg ? { mjpegUrl: livePreviewUrl(segment, 'mjpeg') } : {}),
  }
}

function livePreviewUrl(segment: string, format: 'mp4' | 'mjpeg' = 'mp4'): string {
  return format === 'mjpeg'
    ? `${serverOrigin}/media/v1/preview/mjpeg/${segment}`
    : `${serverOrigin}/media/v1/preview/${segment}/live`
}

export async function inspectLivePreview(id: string, signal: AbortSignal): Promise<string> {
  const deadline = AbortSignal.timeout(18000)
  let response: Response
  try {
    response = await fetchPreviewStream(livePreviewUrl(encodeURIComponent(id)), AbortSignal.any([signal, deadline]))
  } catch (reason) {
    if (deadline.aborted) {
      throw new ApiCallError({ key: 'client_timeout', code: 'NetworkError', severity: 'error', args: [] })
    }
    throw reason
  }
  const contentType = response.headers.get('Content-Type') ?? ''
  void response.body?.cancel().catch(() => undefined)
  return contentType
}

export async function fetchPreviewStream(url: string, signal: AbortSignal): Promise<Response> {
  let response: Response
  try {
    response = await fetch(url, {
      credentials: 'omit',
      redirect: 'error',
      signal,
    })
  } catch {
    throw new ApiCallError({ key: 'client_network_error', code: 'NetworkError', severity: 'error', args: [] })
  }
  if (!response.ok) {
    const body: unknown = await response.json().catch(() => undefined)
    if (isRecord(body) && body.ok === false && isApiError(body.error)) {
      throw new ApiCallError(body.error, response.status)
    }
    throw new ApiCallError({
      key: 'client_malformed_response', code: 'ParseError', severity: 'error', args: [],
    }, response.status)
  }
  return response
}

function isPreview(value: unknown): value is { kind: 'synthetic_mp4' | 'live_mp4'; mjpeg?: boolean } {
  return isRecord(value) && (value.kind === 'synthetic_mp4' || value.kind === 'live_mp4')
    && (value.mjpeg === undefined || typeof value.mjpeg === 'boolean')
}

export function previewRetryDelay(retry: number): number {
  const delay = 500 * 2 ** (retry - 1)
  return Math.round(delay * (1 + Math.random() / 4))
}
