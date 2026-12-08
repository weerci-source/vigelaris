<script lang="ts">
  import { onMount } from 'svelte'
  import CameraRegistry from '../components/cameras/CameraRegistry.svelte'
  import CameraGrid from '../components/monitoring/CameraGrid.svelte'
  import NotificationCenter from '../components/ui/NotificationCenter.svelte'
  import { listCameras } from '../core/cameras.js'
  import { translator, translateError, type Language } from '../core/i18n.js'
  import { toApiError } from '../core/transport.js'
  import { isMember, type ApiError, type Camera } from '../core/types.js'

  const themes = ['system', 'light', 'dark'] as const
  const sections = ['monitoring', 'cameras'] as const

  let darkPreference = $state(false)
  let preferencesLoaded = $state(false)
  let mutating = $state(false)
  let section: typeof sections[number] = $state('monitoring')
  let theme: typeof themes[number] = $state('system')
  let language: Language = $state('ru')
  let t = $derived(translator(language))
  let cameras = $state<Camera[]>()
  let loading = $state(true)
  let loadError = $state<ApiError>()
  let operationError = $state<ApiError>()
  let visibleError = $derived(operationError ?? loadError)
  let refreshSignal: AbortController | undefined

  onMount(() => {
    try {
      const savedTheme = localStorage.getItem('vigelaris.theme')
      const savedLanguage = localStorage.getItem('vigelaris.language')
      if (isMember(themes, savedTheme)) theme = savedTheme
      if (savedLanguage === 'en') language = savedLanguage
    } catch {
      // The session still works when the WebView restricts local storage.
    }
    const media = window.matchMedia('(prefers-color-scheme: dark)')
    const updatePreference = () => { darkPreference = media.matches }
    updatePreference()
    media.addEventListener('change', updatePreference)
    preferencesLoaded = true
    syncNavigation()
    void refresh()
    return () => {
      media.removeEventListener('change', updatePreference)
      refreshSignal?.abort()
    }
  })

  $effect(() => {
    if (!preferencesLoaded) return
    document.documentElement.dataset.theme = theme === 'system' ? (darkPreference ? 'dark' : 'light') : theme
    document.documentElement.lang = language
    try {
      localStorage.setItem('vigelaris.theme', theme)
      localStorage.setItem('vigelaris.language', language)
    } catch {
      // The current selection remains active in memory.
    }
  })

  function syncNavigation() {
    const hash = location.hash.slice(1)
    section = isMember(sections, hash) ? hash : 'monitoring'
  }

  async function refresh() {
    if (mutating) return
    refreshSignal?.abort()
    const controller = new AbortController()
    refreshSignal = controller
    loading = true
    loadError = undefined
    try {
      cameras = await listCameras(controller.signal)
    } catch (error) {
      if (!controller.signal.aborted) loadError = toApiError(error)
    } finally {
      if (refreshSignal === controller) loading = false
    }
  }
</script>

<svelte:window onhashchange={syncNavigation} />

<div class="shell">
  <aside class="sidebar">
    <a class="brand" href="#monitoring">
      <span class="brand-mark" aria-hidden="true">V</span>
      Vigelaris
    </a>
    <nav aria-label={t('navigation')}>
      {#each sections as item}
        <a href={`#${item}`} aria-current={section === item ? 'page' : undefined}>{t(item)}</a>
      {/each}
    </nav>
    <div class="server-status" role="status">
      <span class="status-dot" class:ready={!loading && !loadError} aria-hidden="true"></span>
      {t(loading ? 'server_checking' : loadError ? 'server_unavailable' : 'server_ready')}
    </div>
  </aside>

  <main>
    <header class="page-header">
      <div>
        {#if cameras && !cameras.some(camera => camera.capabilities.live_video)}
          <p class="muted">{t('mock_mode')}</p>
        {/if}
        <h1>{t(section)}</h1>
      </div>

      <div class="toolbar preferences">
        <label for="theme">{t('theme')}</label>
        <select id="theme" class="select" bind:value={theme}>
          {#each themes as value}
            <option {value}>{t(`theme_${value}`)}</option>
          {/each}
        </select>
        <label for="language">{t('language')}</label>
        <select id="language" class="select" bind:value={language}>
          <option value="ru" lang="ru">Русский</option>
          <option value="en" lang="en">English</option>
        </select>
      </div>
    </header>

    <div class="toolbar refresh-bar">
      <button type="button" class="btn" disabled={loading || mutating} onclick={refresh}>
        {t(loading ? 'refreshing' : 'refresh')}
      </button>
    </div>

    <NotificationCenter
      message={visibleError ? translateError(visibleError, language) : undefined}
      detail={visibleError?.request_id ? t('request_id', visibleError.request_id) : undefined}
      dismissal={operationError ? { label: t('close'), action: () => { operationError = undefined } } : undefined}
    />

    {#if !cameras && loading}
      <p role="status">{t('loading')}</p>
    {:else if cameras}
      {#if section === 'cameras'}
        <CameraRegistry
          {cameras} {language} {t}
          refreshing={loading}
          pending={mutating}
          onpending={(value) => { mutating = value }}
          onadded={(camera) => { cameras = [...(cameras ?? []), camera] }}
          onremoved={(id) => { cameras = cameras?.filter(camera => camera.id !== id) }}
          onerror={(error) => { operationError = error }}
        />
      {:else if cameras.length === 0}
        <div class="card empty">
          <p>{t('empty')}</p>
          <a class="btn" href="#cameras">{t('manage_cameras')}</a>
        </div>
      {:else}
        <CameraGrid {cameras} {language} {t} />
      {/if}
    {/if}
  </main>
</div>
