<script lang="ts">
  import { onDestroy } from 'svelte'
  import { translateError, type Language, type Translate } from '../../core/i18n.js'
  import type { CameraProfile } from '../../core/setup.js'
  import { toApiError } from '../../core/transport.js'
  import type { ApiError } from '../../core/types.js'
  import { authenticate, importXiaomiDevice, xiaomiAccounts, xiaomiCatalog,
    type AuthInput, type AuthStep, type XiaomiAccount, type XiaomiDevice } from '../../core/xiaomi.js'

  let { language, t, onprofile }: {
    language: Language
    t: Translate
    onprofile: (profile: CameraProfile) => Promise<void>
  } = $props()

  const formId = $props.id()
  const regions = ['ru', 'cn', 'de', 'sg', 'us', 'tw', 'i2', 'in'] as const
  const controller = new AbortController()
  let username = $state('')
  let password = $state('')
  let code = $state('')
  let step = $state<Exclude<AuthStep, { step: 'complete' }>>()
  let accounts = $state<XiaomiAccount[]>()
  let account = $state('')
  let region = $state('ru')
  let devices = $state<XiaomiDevice[]>()
  let added = $state<string[]>([])
  let busy = $state(false)
  let error = $state<ApiError>()
  let notice = $state<string>()
  let captcha = $state<HTMLCanvasElement>()
  let captchaFailed = $state(false)

  onDestroy(() => controller.abort())

  $effect(() => {
    if (step?.step !== 'captcha' || !captcha) return
    const target = captcha
    const encoded = step.image
    let active = true
    captchaFailed = false
    void drawChallenge(target, encoded, () => active).catch(() => {
      if (active) captchaFailed = true
    })
    return () => { active = false }
  })

  async function drawChallenge(target: HTMLCanvasElement, encoded: string, active: () => boolean) {
    const bytes = Uint8Array.from(atob(encoded), character => character.charCodeAt(0))
    const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }))
    try {
      if (!active()) return
      target.width = bitmap.width
      target.height = bitmap.height
      const context = target.getContext('2d')
      if (!context) throw new Error('Canvas unavailable')
      context.drawImage(bitmap, 0, 0)
    } finally {
      bitmap.close()
    }
  }

  async function run(action: () => Promise<void>) {
    if (busy) return
    busy = true
    error = undefined
    notice = undefined
    try {
      await action()
    } catch (reason) {
      if (controller.signal.aborted) return
      error = toApiError(reason)
      if (error.key === 'setup_xiaomi_session_expired' || error.key === 'setup_xiaomi_auth_failed') {
        step = undefined
      }
    } finally {
      busy = false
    }
  }

  async function refreshAccounts() {
    accounts = await xiaomiAccounts(controller.signal)
    account = accounts[0]?.id ?? ''
    devices = undefined
    added = []
  }

  function submitAuth(event: SubmitEvent) {
    event.preventDefault()
    const input: AuthInput = step
      ? { step: step.step, session: step.session, code }
      : { step: 'login', username, password }
    password = ''
    code = ''
    void run(async () => {
      const next = await authenticate(input, controller.signal)
      step = next.step === 'complete' ? undefined : next
      if (!step) {
        username = ''
        await refreshAccounts()
        notice = t('xiaomi_signed_in')
      }
    })
  }

  function loadDevices(event: SubmitEvent) {
    event.preventDefault()
    void run(async () => {
      devices = undefined
      added = []
      devices = await xiaomiCatalog(account, region, controller.signal)
    })
  }

  function addDevice(device: XiaomiDevice) {
    void run(async () => {
      const profile = await importXiaomiDevice(device.id, controller.signal)
      added = [...added, device.id]
      await onprofile(profile)
      notice = t('xiaomi_camera_added', profile.name)
    })
  }
</script>

<div class="xiaomi-panel">
  <form class="toolbar form-row" onsubmit={submitAuth}>
    {#if step}
      {#if step.step === 'captcha'}
        <canvas aria-label={t('xiaomi_captcha_image')} bind:this={captcha}></canvas>
      {/if}
      <div class="field">
        <label for={`${formId}-code`}>{t(step.step === 'verify' ? 'xiaomi_verify' : 'xiaomi_captcha')}</label>
        {#if step.step === 'verify'}<span class="muted">{t('xiaomi_code_sent', step.destination)}</span>{/if}
        <input class="input" id={`${formId}-code`} type="text" required maxlength="16"
          autocomplete={step.step === 'verify' ? 'one-time-code' : 'off'}
          inputmode={step.step === 'verify' ? 'numeric' : 'text'} bind:value={code} readonly={busy} />
      </div>
      <button class="btn primary" type="submit" disabled={busy || (step.step === 'captcha' && captchaFailed)}>{t('xiaomi_continue')}</button>
      <button class="btn" type="button" disabled={busy} onclick={() => { step = undefined; code = ''; error = undefined }}>{t('cancel')}</button>
    {:else}
      <div class="field">
        <label for={`${formId}-username`}>{t('xiaomi_username')}</label>
        <input class="input" id={`${formId}-username`} autocomplete="username" required
          maxlength="160" bind:value={username} readonly={busy} />
      </div>
      <div class="field">
        <label for={`${formId}-password`}>{t('xiaomi_password')}</label>
        <input class="input" id={`${formId}-password`} type="password" autocomplete="current-password"
          required maxlength="512" bind:value={password} readonly={busy} />
      </div>
      <button class="btn primary" type="submit" disabled={busy}>{t('xiaomi_login')}</button>
      <button class="btn" type="button" disabled={busy} onclick={() => run(refreshAccounts)}>{t('xiaomi_existing_accounts')}</button>
    {/if}
  </form>

  {#if accounts?.length && !step}
    <form class="toolbar form-row" onsubmit={loadDevices}>
      <div class="field">
        <label for={`${formId}-account`}>{t('xiaomi_account')}</label>
        <select class="select" id={`${formId}-account`} bind:value={account} disabled={busy} onchange={() => { devices = undefined }}>
          {#each accounts as item (item.id)}<option value={item.id}>••••{item.suffix}</option>{/each}
        </select>
      </div>
      <div class="field">
        <label for={`${formId}-region`}>{t('xiaomi_region')}</label>
        <select class="select" id={`${formId}-region`} bind:value={region} disabled={busy} onchange={() => { devices = undefined }}>
          {#each regions as item}<option value={item}>{t(`xiaomi_region_${item}`)}</option>{/each}
        </select>
      </div>
      <button class="btn" type="submit" disabled={busy || !account}>{t('xiaomi_load_devices')}</button>
    </form>
  {:else if accounts?.length === 0 && !step}
    <p class="muted">{t('xiaomi_no_accounts')}</p>
  {/if}

  {#if error}
    <p role="alert">{translateError(error, language)}
      {#if error.request_id}<small>{t('request_id', error.request_id)}</small>{/if}
    </p>
  {:else if captchaFailed && step?.step === 'captcha'}
    <p role="alert">{t('xiaomi_captcha_failed')}</p>
  {:else if notice || busy}
    <p role="status">{notice ?? t('setup_wait')}</p>
  {/if}

  {#if devices?.length}
    <ul class="device-list" aria-label={t('xiaomi_devices')}>
      {#each devices as device (device.id)}
        <li>
          <div class="device-name"><strong>{device.name}</strong><small class="muted">{device.address ?? t('setup_xiaomi_no_local_address')}</small></div>
          <button class="btn" type="button" disabled={busy || !device.address || added.includes(device.id)}
            aria-label={t(added.includes(device.id) ? 'xiaomi_added_named' : 'xiaomi_add_named', device.name)}
            onclick={() => addDevice(device)}>{t(added.includes(device.id) ? 'xiaomi_added' : 'xiaomi_add')}</button>
        </li>
      {/each}
    </ul>
  {:else if devices?.length === 0}
    <p role="status">{t('xiaomi_no_devices')}</p>
  {/if}
</div>

<style>
  .xiaomi-panel { display: grid; gap: var(--space-3); margin-block-start: var(--space-3); }
  .form-row { align-items: end; }
  .field { display: grid; gap: var(--space-1); min-inline-size: 0; }
  .device-list { display: grid; list-style: none; padding: 0; margin: 0; }
  .device-list li { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-2); }
  .device-list li + li { border-block-start: 1px solid var(--color-border); }
  .device-name { display: grid; flex: 1; min-inline-size: 0; overflow-wrap: anywhere; }
  canvas { max-inline-size: 100%; }
</style>
