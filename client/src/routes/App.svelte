<script lang="ts">
  import { onMount } from 'svelte'
  import CameraRegistry from '../components/cameras/CameraRegistry.svelte'
  import DesktopSetup from '../components/cameras/DesktopSetup.svelte'
  import CameraGrid from '../components/monitoring/CameraGrid.svelte'
  import BoardPicker from '../components/monitoring/BoardPicker.svelte'
  import NotificationCenter from '../components/ui/NotificationCenter.svelte'
  import NavIcon from '../components/ui/NavIcon.svelte'
  import { listCameras } from '../core/cameras.js'
  import { getSetup, type Board, type DesktopSettings } from '../core/setup.js'
  import { translator, translateError, type Language } from '../core/i18n.js'
  import { bundledDesktop, toApiError } from '../core/transport.js'
  import { isMember, type ApiError, type Camera } from '../core/types.js'

  const themes = ['system', 'light', 'dark'] as const
  const sections = ['monitoring', 'cameras', 'archive', 'recording', 'diagnostics', 'settings'] as const
  const secondary = ['recording', 'diagnostics'] as const

  let darkPreference = $state(false)
  let preferencesLoaded = $state(false)
  let mutating = $state(false)
  let section: typeof sections[number] = $state('monitoring')
  let theme: typeof themes[number] = $state('system')
  let language: Language = $state('ru')
  let t = $derived(translator(language))
  let cameras = $state<Camera[]>()
  let settings = $state<DesktopSettings>()
  let boardId = $state<string>()
  let board = $derived(settings?.boards.find(item => item.id === boardId) ?? settings?.boards[0])
  let boardCameras = $derived.by(() => {
    if (!board || !settings) return []
    const ids = new Set(settings.cameras.filter(profile => profile.board_id === board.id).map(profile => profile.id))
    return cameras?.filter(camera => ids.has(camera.id)) ?? []
  })
  let loading = $state(true)
  let loadError = $state<ApiError>()
  let operationError = $state<ApiError>()
  let visibleError = $derived(operationError ?? loadError)
  let online = $derived(cameras?.filter(camera => camera.connection === 'online' && !camera.capabilities.live_video).length ?? 0)
  let liveConfigured = $derived(cameras?.filter(camera => camera.capabilities.live_video).length ?? 0)
  let refreshSignal: AbortController | undefined

  onMount(() => {
    try {
      const savedTheme = localStorage.getItem('vigelaris.theme')
      const savedLanguage = localStorage.getItem('vigelaris.language')
      boardId = localStorage.getItem('vigelaris.board') ?? undefined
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

  function selectBoard(id: string) {
    boardId = id
    try { localStorage.setItem('vigelaris.board', id) } catch {
      // The selection remains active in memory.
    }
  }

  function boardSaved(saved: Board) {
    if (!settings) return
    settings.boards = settings.boards.some(item => item.id === saved.id)
      ? settings.boards.map(item => item.id === saved.id ? saved : item)
      : [...settings.boards, saved]
    selectBoard(saved.id)
    void refresh()
  }

  async function refresh() {
    if (mutating) return
    refreshSignal?.abort()
    const controller = new AbortController()
    refreshSignal = controller
    loading = true
    loadError = undefined
    try {
      const [registry, desktop] = await Promise.all([
        listCameras(controller.signal),
        bundledDesktop ? getSetup(controller.signal) : undefined,
      ])
      if (!controller.signal.aborted) {
        cameras = registry
        settings = desktop
      }
    } catch (error) {
      if (!controller.signal.aborted) loadError = toApiError(error)
    } finally {
      if (refreshSignal === controller) loading = false
    }
  }
</script>

<svelte:window onhashchange={syncNavigation} />

<div class="shell">
  <header class="app-bar">
    <a class="brand" href="#monitoring">
      <img class="brand-mark" src="/vigelaris.svg" alt="" width="32" height="32" />
      Vigelaris
    </a>
  </header>
  <aside class="sidebar">
    <nav aria-label={t('navigation')}>
      {#each sections as item}
        <a href={`#${item}`} class:secondary={isMember(secondary, item)}
          aria-current={section === item ? 'page' : undefined}>
          <NavIcon name={item} />
          <span>{t(item)}</span>
        </a>
      {/each}
    </nav>
  </aside>

  <main>
    <header class="page-header">
      <div>
        <h1>{t(section)}</h1>
        {#if section === 'monitoring' && cameras}
          <p class="muted overview">
            {bundledDesktop ? t('live_configured', String(boardCameras.length))
              : liveConfigured ? t('live_configured', String(liveConfigured))
              : t('demo_online', String(online), String(cameras.length))}
          </p>
        {/if}
      </div>
      {#if section === 'monitoring' || section === 'cameras' || section === 'diagnostics'}
        <button type="button" class="btn refresh-button" disabled={loading || mutating} onclick={refresh}>
          {t(loading ? 'refreshing' : 'refresh')}
        </button>
      {/if}
    </header>

    <NotificationCenter
      message={visibleError ? translateError(visibleError, language) : undefined}
      detail={visibleError?.request_id ? t('request_id', visibleError.request_id) : undefined}
      dismissal={operationError ? { label: t('close'), action: () => { operationError = undefined } } : undefined}
    />

    {#if section === 'settings'}
      <div class="card preferences toolbar">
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
      {#if bundledDesktop}
        <DesktopSetup network cameras={cameras ?? []} {language} {t} onchanged={refresh} />
      {/if}
      <div class="toolbar mobile-section-links">
        {#each secondary as item}
          <a class="btn" href={`#${item}`}>{t(item)}</a>
        {/each}
      </div>
    {:else if section === 'archive' || section === 'recording'}
      <p class="card module-state">{t(section === 'archive' ? 'archive_unavailable' : 'recording_unavailable')}</p>
    {:else if section === 'diagnostics'}
      <dl class="card module-state diagnostics-list">
        <dt>{t('diagnostics_server')}</dt>
        <dd>{t(loading ? 'server_checking' : loadError ? 'server_unavailable' : 'server_ready')}</dd>
        <dt>{t('cameras')}</dt>
        <dd>{cameras?.length ?? '—'}</dd>
      </dl>
    {:else if !cameras && loading}
      <p role="status">{t('loading')}</p>
    {:else if cameras}
      {#if section === 'cameras' && bundledDesktop}
        <DesktopSetup {cameras} {language} {t} onchanged={refresh} />
      {:else if section === 'cameras'}
        <CameraRegistry
          {cameras} {language} {t}
          refreshing={loading}
          pending={mutating}
          onpending={(value) => { mutating = value }}
          onadded={(camera) => { cameras = [...(cameras ?? []), camera] }}
          onremoved={(id) => { cameras = cameras?.filter(camera => camera.id !== id) }}
          onerror={(error) => { operationError = error }}
        />
      {:else if settings && board}
        <BoardPicker boards={settings.boards} selected={board} {language} {t}
          onselect={selectBoard} onsave={boardSaved} />
        {#if boardCameras.length}
          {#key board.id}
            <CameraGrid cameras={boardCameras} {language} {t} autoPlay />
          {/key}
        {:else}
          <div class="card empty module-state">
            <p>{t('board_empty')}</p>
            <a class="btn" href="#cameras">{t('manage_cameras')}</a>
          </div>
        {/if}
      {:else if cameras.length === 0}
        <div class="card empty module-state">
          <p>{t('empty')}</p>
          <a class="btn" href="#cameras">{t('manage_cameras')}</a>
        </div>
      {:else}
        <CameraGrid {cameras} {language} {t} />
      {/if}
    {/if}
  </main>
  <footer class="server-status" role="status">
    <span class="status-dot" class:ready={!loading && !loadError} aria-hidden="true"></span>
    {t(loading ? 'server_checking' : loadError ? 'server_unavailable' : 'server_ready')}
    {#if cameras && !bundledDesktop && !liveConfigured}<span class="footer-mode">{t('mock_mode')}</span>{/if}
  </footer>
</div>
