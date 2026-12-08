<script lang="ts">
  import { onDestroy } from 'svelte'
  import { translateError, type Language, type Translate } from '../../core/i18n.js'
  import { maxPreviewRetries, previewRetryDelay, requestPreview } from '../../core/preview.js'
  import { ApiCallError, toApiError } from '../../core/transport.js'
  import type { ApiError, Camera } from '../../core/types.js'

  let { camera, language, t }: { camera: Camera; language: Language; t: Translate } = $props()
  let phase = $state<'idle' | 'loading' | 'ready' | 'retrying' | 'failed'>('idle')
  let source = $state<string>()
  let error = $state<ApiError>()
  let video = $state<HTMLVideoElement>()
  let playbackTimer: ReturnType<typeof setTimeout> | undefined
  let retryTimer: ReturnType<typeof setTimeout> | undefined
  let controller: AbortController | undefined
  let retries = $state(0)

  let canOpen = $derived(phase === 'idle' || phase === 'failed')

  function releaseVideo() {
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
    phase = 'idle'
    retries = 0
    error = undefined
  }

  onDestroy(stop)

  function play() {
    stop()
    const active = new AbortController()
    controller = active
    void connect(active)
  }

  async function connect(active: AbortController) {
    phase = 'loading'
    try {
      const url = await requestPreview(camera.id, active.signal)
      if (active.signal.aborted) return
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
    if (recoverable && retries < maxPreviewRetries) {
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
    }, 8000)
  }

  function mediaError(event: Event) {
    if (!source || !video || event.currentTarget !== video) return
    const code = video.error?.code
    fail({ key: 'client_preview_playback', code: 'Unknown', severity: 'error', args: [] }, code !== 3)
  }

  function playing(event: Event) {
    if (!source || event.currentTarget !== video) return
    clearPlaybackTimer()
    error = undefined
    phase = 'ready'
  }

  function waiting(event: Event) {
    if (video && event.currentTarget === video && !video.paused) watchPlayback()
  }
</script>

<div class="preview-content">
  {#if source}
    <video
      bind:this={video}
      src={source}
      aria-label={t('synthetic_video_name', camera.name)}
      crossorigin="anonymous"
      muted autoplay loop playsinline controls
      onplaying={playing}
      onplay={waiting}
      onpause={(event) => {
        if (source && event.currentTarget === video) clearPlaybackTimer()
      }}
      oncanplay={(event) => {
        if (phase === 'loading' && video?.paused) playing(event)
      }}
      onwaiting={waiting}
      onstalled={waiting}
      onerror={mediaError}
    ></video>
  {/if}

  <div class="toolbar">
    <span class="badge">{t('synthetic_video')}</span>
    <button
      class="btn"
      type="button"
      aria-label={t(phase === 'failed' ? 'preview_retry_name' : canOpen ? 'preview_play_name' : 'preview_stop_name', camera.name)}
      onclick={canOpen ? play : stop}
    >
      {t(phase === 'failed' ? 'preview_retry' : canOpen ? 'preview_play' : 'preview_stop')}
    </button>
  </div>

  <div class="muted" role="status">
    {#if phase === 'loading'}
      <p>{t('preview_loading')}</p>
    {:else if phase === 'retrying'}
      <p>{t('preview_retrying', String(retries), String(maxPreviewRetries))}</p>
    {:else if phase === 'failed' && error}
      <p>{translateError(error, language)}</p>
      {#if error.request_id}<p>{t('request_id', error.request_id)}</p>{/if}
    {/if}
  </div>
</div>

<style>
  .preview-content { padding: var(--space-3); }
  video {
    display: block;
    inline-size: 100%;
    aspect-ratio: 16 / 9;
    background: var(--color-preview);
    object-fit: contain;
    margin-block-end: var(--space-3);
  }
  .muted:not(:empty) { margin-block-start: var(--space-2); }
</style>
