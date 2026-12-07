<script lang="ts">
  import { tick } from 'svelte'
  import { addCamera, removeCamera } from '../../core/cameras.js'
  import { translateError, type Language, type Translate } from '../../core/i18n.js'
  import { toApiError } from '../../core/transport.js'
  import type { ApiError, Camera } from '../../core/types.js'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import CameraStatus from './CameraStatus.svelte'

  let { cameras, language, t, refreshing, pending, onpending, onadded, onremoved, onerror }: {
    cameras: Camera[]
    language: Language
    t: Translate
    refreshing: boolean
    pending: boolean
    onpending: (value: boolean) => void
    onadded: (camera: Camera) => void
    onremoved: (id: string) => void
    onerror: (error?: ApiError) => void
  } = $props()

  let name = $state('')
  let fieldError = $state<ApiError>()
  let target = $state<Camera>()
  let input: HTMLInputElement
  let list = $state<HTMLUListElement>()
  const formId = $props.id()

  async function add(event: SubmitEvent) {
    event.preventDefault()
    if (pending || refreshing) return
    onpending(true)
    fieldError = undefined
    onerror()
    try {
      onadded(await addCamera(name))
      name = ''
    } catch (error) {
      const api = toApiError(error)
      if (api.code === 'ValidationError' && api.key.startsWith('validation_camera_name_')) {
        fieldError = api
      } else {
        onerror(api)
      }
    } finally {
      onpending(false)
      await tick()
      input?.focus()
    }
  }

  async function remove() {
    if (!target || pending || refreshing) return
    const id = target.id
    const index = cameras.findIndex(camera => camera.id === id)
    onpending(true)
    onerror()
    let removed = false
    try {
      await removeCamera(id)
      onremoved(id)
      removed = true
    } catch (error) {
      const api = toApiError(error)
      if (api.key === 'camera_not_found') {
        onremoved(id)
        removed = true
      }
      onerror(api)
    } finally {
      onpending(false)
      target = undefined
      if (removed) {
        await tick()
        const buttons = list?.querySelectorAll('button')
        const nextControl = buttons?.[index] ?? buttons?.[index - 1] ?? input
        nextControl?.focus()
      }
    }
  }
</script>

<form class="card form" novalidate onsubmit={add}>
  <div class="field">
    <label for={formId}>{t('camera_name')}</label>
    <input
      bind:this={input}
      bind:value={name}
      id={formId}
      class="input"
      required
      readonly={pending}
      aria-invalid={!!fieldError}
      aria-describedby={fieldError ? `${formId}-error` : undefined}
      oninput={() => { fieldError = undefined }}
    />
    {#if fieldError}
      <small id={`${formId}-error`} class="field-error" role="alert">
        {translateError(fieldError, language)}
      </small>
    {/if}
  </div>
  <button class="btn primary" type="submit" disabled={pending || refreshing}>
    {t(pending && !target ? 'adding' : 'add_camera')}
  </button>
</form>

{#if cameras.length === 0}
  <p class="card empty">{t('empty')}</p>
{:else}
  <ul class="card registry" bind:this={list}>
    {#each cameras as camera (camera.id)}
      <li>
        <span class="name">{camera.name}</span>
        <CameraStatus state={camera.connection} {t} />
        <button
          class="btn"
          type="button"
          disabled={pending || refreshing}
          aria-label={t('remove_camera', camera.name)}
          onclick={() => { target = camera }}
        >{t('remove')}</button>
      </li>
    {/each}
  </ul>
{/if}

{#if target}
  <ConfirmDialog
    title={t('remove_title', target.name)}
    detail={t('remove_detail')}
    cancel={t('cancel')}
    confirm={t(pending ? 'removing' : 'remove')}
    busy={pending}
    onconfirm={remove}
    onclose={() => { target = undefined }}
  />
{/if}

<style>
  .form {
    display: flex;
    flex-wrap: wrap;
    align-items: start;
    gap: var(--space-3);
    padding: var(--space-4);
    margin-block-end: var(--space-4);
  }
  .field { flex: 1 1 16rem; display: grid; gap: var(--space-2); }
  form button { align-self: start; margin-block-start: calc(var(--font-body) * 1.5 + var(--space-2)); }
  .registry { list-style: none; padding: 0; margin: 0; }
  .registry li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) max-content max-content;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
  }
  .registry li + li { border-block-start: 1px solid var(--color-border); }
  .name { font-weight: var(--weight-semibold); overflow-wrap: anywhere; }

  @media (max-width: 36rem) {
    form button { margin: 0; }
    .registry li { grid-template-columns: 1fr auto; }
    .registry .name { grid-column: 1 / -1; }
  }
</style>
