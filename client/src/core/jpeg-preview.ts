import { fetchPreviewStream } from './preview.js'
import { ApiCallError } from './transport.js'

const maxFrameBytes = 512 * 1024

function frameError(key: string): ApiCallError {
  return new ApiCallError({ key, code: 'Unknown', severity: 'error', args: [] })
}

export async function playJpegPreview(
  url: string, canvas: HTMLCanvasElement, signal: AbortSignal, onFrame: () => void,
): Promise<void> {
  const context = canvas.getContext('2d')
  if (!context) throw frameError('client_preview_format')

  const response = await fetchPreviewStream(url, signal)
  if (!response.body || response.headers.get('Content-Type') !== 'application/octet-stream') {
    void response.body?.cancel().catch(() => undefined)
    throw frameError('client_preview_format')
  }
  const reader = response.body.getReader()
  let input: Uint8Array<ArrayBufferLike> = new Uint8Array()
  let offset = 0

  async function readExactly(length: number): Promise<ArrayBuffer | undefined> {
    const bytes = new Uint8Array(length)
    let filled = 0
    while (filled < length) {
      if (offset === input.length) {
        const next = await reader.read().catch(() => {
          throw new ApiCallError({ key: 'client_network_error', code: 'NetworkError', severity: 'error', args: [] })
        })
        if (next.done) {
          if (filled > 0) throw frameError('client_preview_stalled')
          return undefined
        }
        input = next.value
        offset = 0
      }
      const count = Math.min(input.length - offset, length - filled)
      bytes.set(input.subarray(offset, offset + count), filled)
      offset += count
      filled += count
    }
    return bytes.buffer
  }

  try {
    while (!signal.aborted) {
      const prefix = await readExactly(4)
      if (!prefix) return
      const length = new DataView(prefix).getUint32(0)
      if (length === 0 || length > maxFrameBytes) throw frameError('client_preview_format')
      const frame = await readExactly(length)
      if (!frame) throw frameError('client_preview_stalled')
      const bitmap = await createImageBitmap(new Blob([frame], { type: 'image/jpeg' }))
        .catch(() => { throw frameError('client_preview_decode') })
      try {
        if (signal.aborted) return
        if (canvas.width !== bitmap.width) canvas.width = bitmap.width
        if (canvas.height !== bitmap.height) canvas.height = bitmap.height
        context.drawImage(bitmap, 0, 0)
        onFrame()
      } finally {
        bitmap.close()
      }
    }
  } finally {
    void reader.cancel().catch(() => undefined)
  }
}
