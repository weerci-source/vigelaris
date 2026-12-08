import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { addCamera, listCameras, removeCamera } from '../.test-build/core/cameras.js'
import { translateError } from '../.test-build/core/i18n.js'
import { ApiCallError, toApiError } from '../.test-build/core/transport.js'

async function read(path) {
  return readFile(new URL(path, import.meta.url), 'utf8')
}

const cameras = JSON.parse(await read('../../tests/contracts/cameras.json'))
const validation = JSON.parse(await read('../../tests/contracts/validation.json'))

test('accepts the Rust camera snapshot and uses the versioned API', async t => {
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    assert.equal(url, 'http://127.0.0.1:4317/api/v1/cameras')
    assert.equal(options.credentials, 'omit')
    return Response.json(cameras)
  })
  const snapshot = await listCameras()
  assert.equal(snapshot.length, 4)
  assert.equal(snapshot[2].connection, 'offline')
  assert.equal(snapshot[0].capabilities.live_video, false)
})

test('creates and removes by stable ID', async t => {
  const camera = cameras.data[0]
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    if (options.method === 'POST') {
      assert.equal(options.headers['Content-Type'], 'application/json')
      assert.deepEqual(JSON.parse(options.body), { name: camera.name })
      return Response.json({ ok: true, data: camera }, { status: 201 })
    }
    assert.equal(options.method, 'DELETE')
    assert.ok(url.endsWith(`/cameras/${camera.id}`))
    return Response.json({ ok: true, data: null })
  })
  assert.deepEqual(await addCamera(camera.name), camera)
  assert.equal(await removeCamera(camera.id), null)
})

test('preserves API errors and translates arguments in both languages', async t => {
  t.mock.method(globalThis, 'fetch', async () => Response.json(validation, { status: 422 }))
  await assert.rejects(addCamera('я'.repeat(81)), error => {
    assert.ok(error instanceof ApiCallError)
    assert.equal(error.status, 422)
    const api = toApiError(error)
    assert.deepEqual(api, validation.error)
    assert.match(translateError(api, 'ru'), /не более 80/)
    assert.match(translateError(api, 'en'), /at most 80/)
    return true
  })
})

test('distinguishes malformed HTTP 500 and proper API error from network', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', async () => new Response('technical', { status: 500 }))
  await assert.rejects(listCameras(), { status: 500, api: { key: 'client_malformed_response', code: 'ParseError', severity: 'error', args: [] } })

  const api = { key: 'internal_error', code: 'InternalError', severity: 'critical', args: [] }
  fetch.mock.mockImplementation(async () => Response.json({ ok: false, error: api }, { status: 500 }))
  await assert.rejects(listCameras(), { status: 500, api })

  fetch.mock.mockImplementation(async () => { throw new TypeError('secret') })
  await assert.rejects(listCameras(), error => toApiError(error).key === 'client_network_error')
})

test('cancellation and timeout keep different keys', async t => {
  t.mock.method(globalThis, 'fetch', async (_, { signal }) => {
    signal.throwIfAborted()
    return new Promise((_, reject) => {
      signal.addEventListener('abort', () => reject(signal.reason), { once: true })
    })
  })

  const cancelled = new AbortController()
  cancelled.abort()
  await assert.rejects(listCameras(cancelled.signal), error => toApiError(error).key === 'client_aborted')

  const setTimer = globalThis.setTimeout
  t.mock.method(globalThis, 'setTimeout', (callback, delay, ...args) =>
    setTimer(callback, delay === 8000 ? 1 : delay, ...args))
  await assert.rejects(listCameras(), error => toApiError(error).key === 'client_timeout')
})

test('missing translations and unexpected errors use safe text', async () => {
  for (const language of ['ru', 'en']) {
    const dictionary = JSON.parse(await read(`../src/locales/${language}.json`))
    const keyCatalog = await read('../../crates/core-models/src/keys.rs')
    const keys = Array.from(keyCatalog.matchAll(/= "([a-z_]+)";/g), match => match[1])
    for (const key of keys) assert.ok(dictionary[key], `${language}: ${key}`)
    for (const key of ['private-token', 'constructor', '__proto__']) {
      assert.equal(translateError({ ...validation.error, key }, language), dictionary.unknown_error)
    }
    assert.equal(translateError({ ...validation.error, args: [] }, language), dictionary.unknown_error)
    assert.equal(translateError(toApiError(new Error('private-path')), language), dictionary.client_internal_error)
  }
})

test('resolves a synthetic preview to the fixed media origin', async t => {
  const { requestPreview } = await import('../.test-build/core/preview.js')
  const id = cameras.data[0].id
  const fetch = t.mock.method(globalThis, 'fetch', async url => {
    assert.equal(url, `http://127.0.0.1:4317/api/v1/cameras/${id}/preview`)
    return Response.json({ ok: true, data: { kind: 'synthetic_mp4', url: 'https://other.example' } })
  })
  assert.deepEqual(await requestPreview(id, new AbortController().signal),
    { url: `http://127.0.0.1:4317/media/v1/preview/${id}` })

  fetch.mock.mockImplementation(async () => Response.json({
    ok: true, data: { kind: 'live_mp4', mjpeg: true, url: 'https://other.example' },
  }))
  assert.deepEqual(await requestPreview(id, new AbortController().signal), {
    url: `http://127.0.0.1:4317/media/v1/preview/${id}/live`,
    mjpegUrl: `http://127.0.0.1:4317/media/v1/preview/mjpeg/${id}`,
  })

  fetch.mock.mockImplementation(async () => Response.json({
    ok: false,
    error: { key: 'preview_unavailable', code: 'CameraError', severity: 'error', args: [] },
  }, { status: 503 }))
  await assert.rejects(requestPreview(id, new AbortController().signal),
    error => error.status === 503 && error.api.key === 'preview_unavailable')
})

test('applies bounded exponential backoff with jitter to preview retries', async t => {
  const { maxPreviewRetries, previewRetryDelay } = await import('../.test-build/core/preview.js')
  const random = t.mock.method(Math, 'random', () => 0)
  assert.equal(maxPreviewRetries, 3)
  assert.deepEqual([1, 2, 3].map(previewRetryDelay), [500, 1000, 2000])
  random.mock.mockImplementation(() => 0.8)
  assert.deepEqual([1, 2, 3].map(previewRetryDelay), [600, 1200, 2400])
})

test('diagnoses a live player error using the media route without retaining its body', async t => {
  const { inspectLivePreview } = await import('../.test-build/core/preview.js')
  const id = cameras.data[0].id
  const requestId = 'c60583b5-a8d2-48c2-9dd7-c799f74e956f'
  let cancelled = false
  const fetch = t.mock.method(globalThis, 'fetch', async url => {
    assert.equal(url, `http://127.0.0.1:4317/media/v1/preview/${id}/live`)
    const body = new ReadableStream({ cancel: () => { cancelled = true } })
    return new Response(body, { headers: { 'Content-Type': 'video/mp4; codecs="hvc1"' } })
  })
  const signal = new AbortController().signal
  assert.equal(await inspectLivePreview(id, signal), 'video/mp4; codecs="hvc1"')
  assert.equal(cancelled, true)
  fetch.mock.mockImplementation(async () => Response.json({
    ok: false,
    error: { key: 'preview_unavailable', code: 'CameraError', severity: 'error', args: [], request_id: requestId },
  }, { status: 503 }))
  await assert.rejects(inspectLivePreview(id, signal), error =>
    error.status === 503 && error.api.request_id === requestId)
})
