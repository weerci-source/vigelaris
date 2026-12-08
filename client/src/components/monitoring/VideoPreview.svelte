<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte'
  import { playJpegPreview } from '../../core/jpeg-preview.js'
  import { translateError, type Language, type Translate } from '../../core/i18n.js'
  import { inspectLivePreview, maxPreviewRetries, previewRetryDelay, requestPreview } from '../../core/preview.js'
  import { ApiCallError, toApiError } from '../../core/transport.js'
  import type { ApiError, Camera } from '../../core/types.js'

  let { camera, language, t, autoPlay = false }: {
    camera: Camera; language: Language; t: Translate; autoPlay?: boolean
  } = $props()
  let phase = $state<'idle' | 'loading' | 'checking' | 'ready' | 'retrying' | 'failed'>('idle')
  let source = $state<string>()
  let error = $state<ApiError>()
  let video = $state<HTMLVideoElement>()
  let canvas = $state<HTMLCanvasElement>()
  let jpegController: AbortController | undefined
  let useMjpeg = $state(false)
  let mjpegUrl: string | undefined
  let playingNow = $state(false)
  let playbackTimer: ReturnType<typeof setTimeout> | undefined
  let retryTimer: ReturnType<typeof setTimeout> | undefined
  let controller: AbortController | undefined
  let retries = $state(0)

  let canOpen = $derived(phase === 'idle' || phase === 'failed')
  let live = $derived(camera.capabilities.live_video)

  function releaseVideo() {
    jpegController?.abort()
    jpegController = undefined
    playingNow = false
    source = undefined
    if (video) {
      video.pause()
      video.removeAttribute('src')
      video.load()
    }
  }

  function clearPlaybackTimer() {
    clearTimeout(playbackTimer)
    playbackTimer = undefined
  }

  function stop() {
    controller?.abort()
    controller = undefined
    clearPlaybackTimer()
    clearTimeout(retryTimer)
    releaseVideo()
    useMjpeg = false
    mjpegUrl = undefined
    phase = 'idle'
    retries = 0
    error = undefined
  }

  onDestroy(stop)
  onMount(() => {
    if (autoPlay && live) play()
  })

  function play() {
    stop()
    const active = new AbortController()
    controller = active
    void connect(active)
  }

  async function connect(active: AbortController) {
    phase = 'loading'
    try {
      const { url, mjpegUrl: compatibleUrl } = await requestPreview(camera.id, active.signal)
      if (active.signal.aborted) return
      mjpegUrl = compatibleUrl
      if (useMjpeg && mjpegUrl) {
        void showMjpeg(mjpegUrl, active)
        return
      }
      useMjpeg = false
      source = url
      watchPlayback()
    } catch (reason) {
      if (active.signal.aborted) return
      const api = toApiError(reason)
      fail(api, api.code === 'NetworkError' || (reason instanceof ApiCallError && reason.status === 503))
    }
  }

  function fail(problem: ApiError, recoverable: boolean) {
    const active = controller
    if (!active || active.signal.aborted) return
    clearPlaybackTimer()
    releaseVideo()
    error = problem
    if (recoverable && problem.key !== 'preview_source_timeout' && retries < maxPreviewRetries) {
      retries += 1
      phase = 'retrying'
      retryTimer = setTimeout(() => { void connect(active) }, previewRetryDelay(retries))
    } else {
      active.abort()
      controller = undefined
      phase = 'failed'
    }
  }

  function watchPlayback() {
    if (playbackTimer !== undefined || !source) return
    playbackTimer = setTimeout(() => {
      fail({ key: 'client_preview_stalled', code: 'NetworkError', severity: 'error', args: [] }, true)
    }, live ? 18000 : 8000)
  }

  async function mediaError(event: Event) {
    if (!source || !video || event.currentTarget !== video) return
    const element = video
    const code = element.error?.code
    const active = controller
    if (!live || !active) {
      fail({ key: 'client_preview_playback', code: 'Unknown', severity: 'error', args: [] }, code !== 3)
      return
    }

    clearPlaybackTimer()
    releaseVideo()
    phase = 'checking'
    try {
      const format = await inspectLivePreview(camera.id, active.signal)
      if (active.signal.aborted || controller !== active) return
      if (mjpegUrl && (code === MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED || code === MediaError.MEDIA_ERR_DECODE)) {
        void showMjpeg(mjpegUrl, active)
        return
      }
      let key = 'client_preview_format'
      if (code === MediaError.MEDIA_ERR_DECODE) key = 'client_preview_decode'
      if (code === MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED && format && !element.canPlayType(format)) {
        key = 'client_preview_codec'
      }
      fail({ key, code: 'Unknown', severity: 'error', args: [] }, code === MediaError.MEDIA_ERR_NETWORK)
    } catch (reason) {
      if (active.signal.aborted || controller !== active) return
      const api = toApiError(reason)
      fail(api, api.code === 'NetworkError' || (reason instanceof ApiCallError && reason.status === 503))
    }
  }

  async function showMjpeg(url: string, active: AbortController) {
    useMjpeg = true
    phase = 'loading'
    source = url
    const attempt = new AbortController()
    jpegController = attempt
    const signal = AbortSignal.any([active.signal, attempt.signal])
    watchPlayback()
    await tick()
    if (signal.aborted || !canvas) return
    try {
      await playJpegPreview(url, canvas, signal, () => {
        clearPlaybackTimer()
        error = undefined
        phase = 'ready'
        playingNow = true
        watchPlayback()
      })
      if (signal.aborted) return
      fail({ key: 'client_preview_stalled', code: 'NetworkError', severity: 'error', args: [] }, true)
    } catch (reason) {
      if (signal.aborted) return
      const api = toApiError(reason)
      fail(api, api.key === 'client_preview_stalled' || api.code === 'NetworkError'
        || (reason instanceof ApiCallError && reason.status === 503))
    }
  }

  function playing(event: Event) {
    if (!source || event.currentTarget !== video) return
    clearPlaybackTimer()
    error = undefined
    phase = 'ready'
    playingNow = event.type === 'playing'
  }

  function waiting(event: Event) {
    if (video && event.currentTarget === video && !video.paused) {
      if (event.type !== 'play') playingNow = false
      watchPlayback()
    }
  }

  function ended(event: Event) {
    if (live && source && event.currentTarget === video) {
      fail({ key: 'client_preview_stalled', code: 'NetworkError', severity: 'error', args: [] }, true)
    }
  }
</script>

<div class="preview-content">
  {#if source && useMjpeg}
    <canvas bind:this={canvas} aria-label={t('live_video_name', camera.name)}></canvas>
  {:else if source}
    <video
      bind:this={video}
      src={source}
      aria-label={t(live ? 'live_video_name' : 'synthetic_video_name', camera.name)}
      crossorigin="anonymous"
      muted autoplay loop={!live} playsinline controls
      onplaying={playing}
      onplay={waiting}
      onpause={(event) => {
        if (source && event.currentTarget === video) {
          playingNow = false
          clearPlaybackTimer()
        }
      }}
      oncanplay={(event) => {
        if (phase === 'loading' && video?.paused) playing(event)
      }}
      onwaiting={waiting}
      onstalled={waiting}
      onerror={mediaError}
      onended={ended}
    ></video>
  {/if}

  <div class="toolbar">
    {#if !live || playingNow}
      <span class="badge">{t(useMjpeg ? 'live_video_compatible' : live ? 'live_video' : 'synthetic_video')}</span>
    {/if}
    <button
      class="btn"
      type="button"
      aria-label={t(phase === 'failed' ? 'preview_retry_name' : canOpen
        ? (live ? 'live_play_name' : 'preview_play_name') : 'preview_stop_name', camera.name)}
      onclick={canOpen ? play : stop}
    >
      {t(phase === 'failed' ? 'preview_retry' : canOpen ? 'preview_play' : 'preview_stop')}
    </button>
  </div>

  <div class="muted" role="status">
    {#if phase === 'loading'}
      <p>{t('preview_loading')}</p>
    {:else if phase === 'checking'}
      <p>{t('preview_checking')}</p>
    {:else if phase === 'retrying'}
      <p>{t('preview_retrying', String(retries), String(maxPreviewRetries))}</p>
    {/if}
    {#if (phase === 'retrying' || phase === 'failed') && error}
      <p>{translateError(error, language)}</p>
      {#if error.key === 'preview_source_timeout'}
        <p><a href="#cameras">{t('manage_cameras')}</a></p>
      {/if}
      {#if error.request_id}<p>{t('request_id', error.request_id)}</p>{/if}
    {/if}
  </div>
</div>

<style>
  .preview-content { padding: var(--space-3); }
  video, canvas {
    display: block;
    inline-size: 100%;
    aspect-ratio: 16 / 9;
    background: var(--color-preview);
    object-fit: contain;
    margin-block-end: var(--space-3);
  }
  .muted:not(:empty) { margin-block-start: var(--space-2); }
</style>
