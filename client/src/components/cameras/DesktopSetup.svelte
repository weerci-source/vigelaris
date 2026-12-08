<script lang="ts">
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import CameraStatus from './CameraStatus.svelte'
  import XiaomiSetup from './XiaomiSetup.svelte'
  import { checkProfile, getSetup, importStreams, loadStreams, placeCamera, removeProfile, saveGateway, saveProfile, type Board, type CameraProfile } from '../../core/setup.js'
  import { translateError, type Language, type Translate } from '../../core/i18n.js'
  import { toApiError } from '../../core/transport.js'
  import type { ApiError, Camera } from '../../core/types.js'

  let { network = false, cameras, language, t, onchanged }: {
    network?: boolean
    cameras: Camera[]
    language: Language
    t: Translate
    onchanged: () => Promise<void>
  } = $props()

  const formId = $props.id()
  let busy = $state(false)
  let ready = $state(false)
  let streams = $state<string[]>()
  let profiles = $state<CameraProfile[]>([])
  let boards = $state<Board[]>([])
  let placementTarget = $state<CameraProfile>()
  let destination = $state('')
  let port = $state<number | undefined>()
  let jpeg = $state(false)
  let name = $state('')
  let stream = $state('')
  let editing = $state<string>()
  let removing = $state<CameraProfile>()
  let accessTarget = $state<CameraProfile>()
  let address = $state('')
  let tools = $state<string[]>([])
  let notice = $state<string>()
  let error = $state<ApiError>()
  const controller = new AbortController()

  onMount(() => {
    void run(async () => {
      const settings = await getSetup(controller.signal)
      profiles = settings.cameras
      boards = settings.boards
      port = settings.gateway_port
      jpeg = settings.jpeg
      ready = true
      tools = await invoke<string[]>('host_tools').catch(() => [])
    })
    return () => controller.abort()
  })

  async function run(action: () => Promise<void>) {
    if (busy) return
    busy = true
    error = undefined
    notice = undefined
    try {
      await action()
    } catch (reason) {
      if (!controller.signal.aborted) error = toApiError(reason)
    } finally {
      busy = false
    }
  }

  function reset() {
    editing = undefined
    name = ''
    stream = ''
  }

  function submitPlacement(event: SubmitEvent) {
    event.preventDefault()
    const target = placementTarget
    if (!target) return
    void run(async () => {
      const profile = await placeCamera(target.id, destination || null)
      profiles = profiles.map(item => item.id === profile.id ? profile : item)
      placementTarget = undefined
      notice = t('setup_saved')
      await onchanged()
    })
  }

  function edit(profile: CameraProfile) {
    editing = profile.id
    name = profile.name
    stream = profile.stream
    notice = undefined
    error = undefined
    document.getElementById(`${formId}-name`)?.focus()
  }

  function submitCamera(event: SubmitEvent) {
    event.preventDefault()
    void run(async () => {
      const profile = await saveProfile(name, stream, editing)
      profiles = editing ? profiles.map(value => value.id === profile.id ? profile : value) : [...profiles, profile]
      reset()
      notice = t('setup_saved')
      await onchanged()
    })
  }

  function remove() {
    const target = removing
    if (!target) return
    void run(async () => {
      await removeProfile(target.id)
      profiles = profiles.filter(profile => profile.id !== target.id)
      if (editing === target.id) reset()
      removing = undefined
      await onchanged()
      document.getElementById(`${formId}-name`)?.focus()
    })
  }

  function discover() {
    void run(async () => {
      streams = await loadStreams(controller.signal)
      notice = t('setup_stream_count', String(streams.length))
    })
  }

  function importAvailable() {
    void run(async () => {
      const added = await importStreams(controller.signal)
      profiles = [...profiles, ...added]
      notice = t('setup_imported', String(added.length))
      await onchanged()
    })
  }

  async function addXiaomiProfile(profile: CameraProfile) {
    if (!profiles.some(item => item.id === profile.id)) profiles = [...profiles, profile]
    await onchanged()
  }

  function check(profile: CameraProfile) {
    void run(async () => {
      try {
        await checkProfile(profile.id, controller.signal)
        notice = t('setup_video_ready', profile.name)
      } finally {
        if (!controller.signal.aborted) await onchanged()
      }
    })
  }

  function submitNetwork(event: SubmitEvent) {
    event.preventDefault()
    const next = port
    if (next === undefined) return
    void run(async () => {
      await saveGateway(next)
      streams = undefined
      notice = t('setup_saved')
      await onchanged()
    })
  }

  function launchTool(command: 'open_xiaomi_routing' | 'open_camera_access', args?: Record<string, string | boolean>) {
    void run(async () => {
      try {
        await invoke(command, args)
        if (command === 'open_camera_access') accessTarget = undefined
        notice = t(command === 'open_xiaomi_routing' ? 'setup_routing_started'
          : args?.persistent ? 'setup_access_persistent_started' : 'setup_access_started')
      } catch (reason) {
        error = {
          key: reason === 'setup_camera_address_invalid' ? reason : 'setup_host_tool_unavailable',
          code: 'ValidationError', severity: 'warning', args: [],
        }
      }
    })
  }

  function submitAccess(event: SubmitEvent) {
    event.preventDefault()
    const persistent = event.submitter?.getAttribute('value') === 'persistent'
    if (accessTarget) {
      launchTool('open_camera_access', { address, alias: accessTarget.stream, name: accessTarget.name, persistent })
    }
  }
</script>

{#if error}
  <div class="card feedback" role="alert">
    <p>{translateError(error, language)}</p>
    {#if error.request_id}<p class="muted">{t('request_id', error.request_id)}</p>{/if}
  </div>
{:else if notice || busy}
  <p class="feedback" role="status">{notice ?? t('setup_wait')}</p>
{/if}

{#if ready}
  {#if network}
    <section class="card panel" aria-labelledby={`${formId}-network`}>
      <h2 id={`${formId}-network`}>{t('setup_network')}</h2>
      <p class="muted">{t('setup_gateway_hint')}</p>
      <form class="toolbar" onsubmit={submitNetwork}>
        <div class="field">
          <label for={`${formId}-port`}>{t('setup_gateway_port')}</label>
          <input class="input network-port" id={`${formId}-port`} type="number" min="1" max="65535"
            step="1" required bind:value={port} readonly={busy} />
        </div>
        <button class="btn primary" type="submit" disabled={busy}>{t('setup_save')}</button>
        <button class="btn" type="button" disabled={busy} onclick={discover}>{t('setup_check_gateway')}</button>
      </form>
      <p class="muted">{t(jpeg ? 'setup_jpeg_on' : 'setup_jpeg_off')}</p>
      <p class="muted">{t('setup_network_scope')}</p>
      {#if tools.includes('xiaomi_routing')}
        <div><button class="btn" type="button" disabled={busy}
          onclick={() => launchTool('open_xiaomi_routing')}>{t('setup_routing')}</button></div>
      {/if}
    </section>
  {:else}
    <section class="card panel" aria-labelledby={`${formId}-profile`}>
      <h2 id={`${formId}-profile`}>{t(editing ? 'setup_edit_camera' : 'setup_add_camera')}</h2>
      <form class="profile-form" onsubmit={submitCamera}>
        <div class="field">
          <label for={`${formId}-name`}>{t('camera_name')}</label>
          <input class="input" id={`${formId}-name`} bind:value={name} required readonly={busy} />
        </div>
        <div class="field">
          <label for={`${formId}-stream`}>{t('setup_stream_alias')}</label>
          <input class="input" id={`${formId}-stream`} list={`${formId}-streams`}
            bind:value={stream} required readonly={busy} autocomplete="off" />
          <datalist id={`${formId}-streams`}>
            {#each streams ?? [] as alias (alias)}<option value={alias}></option>{/each}
          </datalist>
        </div>
        <div class="toolbar">
          <button class="btn primary" type="submit" disabled={busy}>{t('setup_save')}</button>
          <button class="btn" type="button" disabled={busy} onclick={discover}>{t('setup_load_streams')}</button>
          {#if editing}<button class="btn" type="button" disabled={busy} onclick={reset}>{t('cancel')}</button>{/if}
        </div>
      </form>
      {#if streams?.length}
        <div class="toolbar">
          <button type="button" class="btn" disabled={busy} onclick={importAvailable}>{t('setup_import_streams')}</button>
          {#each streams as alias (alias)}
            <button type="button" class="btn" disabled={busy}
              onclick={() => { stream = alias; if (!name.trim()) name = alias }}>{alias}</button>
          {/each}
        </div>
      {/if}
    </section>

    <details class="card panel">
      <summary>{t('xiaomi_title')}</summary>
      <XiaomiSetup {language} {t} onprofile={addXiaomiProfile} />
    </details>

    {#if accessTarget}
      <section class="card panel" aria-labelledby={`${formId}-access-title`}>
        <h2 id={`${formId}-access-title`}>{t('setup_access_for', accessTarget.name)}</h2>
        <p class="muted">{t('setup_access_hint')}</p>
        {#if tools.includes('c300_ufw')}<p class="muted">{t('setup_access_persistent_hint')}</p>{/if}
        <form class="toolbar" onsubmit={submitAccess}>
          <div class="field">
            <label for={`${formId}-address`}>{t('setup_camera_address')}</label>
            <input id={`${formId}-address`} class="input network-port" bind:value={address} required readonly={busy} />
          </div>
          <button class="btn primary" type="submit" disabled={busy}>{t('setup_access_open')}</button>
          {#if tools.includes('c300_ufw')}
            <button class="btn" type="submit" value="persistent" disabled={busy}>{t('setup_access_persistent')}</button>
          {/if}
          <button class="btn" type="button" disabled={busy} onclick={() => { accessTarget = undefined }}>{t('cancel')}</button>
        </form>
      </section>
    {/if}

    {#if placementTarget}
      <section class="card panel" aria-labelledby={`${formId}-placement`}>
        <h2 id={`${formId}-placement`}>{t('board_place_camera', placementTarget.name)}</h2>
        <form class="toolbar" onsubmit={submitPlacement}>
          <div class="field">
            <label for={`${formId}-board`}>{t('board_select')}</label>
            <select class="select" id={`${formId}-board`} bind:value={destination} disabled={busy}>
              <option value="">{t('board_unassigned')}</option>
              {#each boards as board (board.id)}
                <option value={board.id}>{board.name}</option>
              {/each}
            </select>
          </div>
          <button class="btn primary" type="submit" disabled={busy}>{t('setup_save')}</button>
          <button class="btn" type="button" disabled={busy} onclick={() => { placementTarget = undefined }}>{t('cancel')}</button>
        </form>
      </section>
    {/if}

    {#if profiles.length}
      <ul class="card profile-list">
        {#each profiles as profile (profile.id)}
          <li>
            <div class="profile-name">
              <strong>{profile.name}</strong>
              <small class="muted">{profile.stream} · {boards.find(item => item.id === profile.board_id)?.name ?? t('board_unassigned')}</small>
            </div>
            <CameraStatus state={cameras.find(camera => camera.id === profile.id)?.connection ?? 'unknown'} {t} />
            <div class="toolbar">
              <button class="btn" type="button" disabled={busy} onclick={() => check(profile)}>{t('setup_check_video')}</button>
              <button class="btn" type="button" disabled={busy} onclick={() => {
                placementTarget = profile
                destination = profile.board_id ?? boards[0]?.id ?? ''
              }}>{t('board_select')}</button>
              {#if port === 1984 && tools.includes('c300_access')}
                <button class="btn" type="button" disabled={busy}
                  onclick={() => { accessTarget = profile; address = '' }}>{t('setup_access')}</button>
              {/if}
              <button class="btn" type="button" disabled={busy} onclick={() => edit(profile)}>{t('setup_edit')}</button>
              <button class="btn" type="button" disabled={busy} onclick={() => { removing = profile }}>{t('remove')}</button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
{/if}

{#if removing}
  <ConfirmDialog title={t('remove_title', removing.name)} detail={t('setup_remove_detail')}
    cancel={t('cancel')} confirm={t('remove')} {busy} onconfirm={remove}
    onclose={() => { removing = undefined }} />
{/if}

<style>
  .panel { display: grid; gap: var(--space-3); padding: var(--space-4); margin-block: var(--space-4); }
  .panel .toolbar { align-items: end; }
  .panel h2 { font-size: var(--font-subtitle); }
  .profile-form { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); gap: var(--space-3); }
  .profile-form .toolbar { grid-column: 1 / -1; }
  .field { display: grid; gap: var(--space-1); min-inline-size: 0; }
  .network-port { inline-size: 9rem; }
  .profile-list { list-style: none; padding: 0; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-3); padding: var(--space-3); }
  li + li { border-block-start: 1px solid var(--color-border); }
  .profile-name { min-inline-size: 8rem; overflow-wrap: anywhere; display: grid; flex: 1; }
  .feedback { padding: var(--space-3); margin-block: var(--space-2); }
</style>
