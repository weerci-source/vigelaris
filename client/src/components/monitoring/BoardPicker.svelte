<script lang="ts">
  import { translateError, type Language, type Translate } from '../../core/i18n.js'
  import { saveBoard, type Board } from '../../core/setup.js'
  import { toApiError } from '../../core/transport.js'
  import type { ApiError } from '../../core/types.js'

  let { boards, selected, language, t, onselect, onsave }: {
    boards: Board[]
    selected: Board
    language: Language
    t: Translate
    onselect: (id: string) => void
    onsave: (board: Board) => void
  } = $props()

  const fieldId = $props.id()
  let edit = $state<'create' | 'rename'>()
  let name = $state('')
  let busy = $state(false)
  let error = $state<ApiError>()

  function start(mode: 'create' | 'rename') {
    edit = mode
    name = mode === 'rename' ? selected.name : ''
    error = undefined
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (busy || !edit) return
    busy = true
    error = undefined
    try {
      onsave(await saveBoard(name, edit === 'rename' ? selected.id : undefined))
      edit = undefined
    } catch (reason) {
      error = toApiError(reason)
    } finally {
      busy = false
    }
  }
</script>

<div class="toolbar board-bar" role="group" aria-label={t('boards')}>
  {#each boards as board (board.id)}
    <button class="btn" class:primary={selected.id === board.id} aria-pressed={selected.id === board.id}
      disabled={busy} type="button" onclick={() => { edit = undefined; onselect(board.id) }}>{board.name}</button>
  {/each}
  <button class="btn" type="button" disabled={busy} onclick={() => start('create')}>{t('board_create')}</button>
  <button class="btn" type="button" disabled={busy} onclick={() => start('rename')}>{t('board_rename')}</button>
</div>
{#if edit}
  <form class="toolbar board-bar" onsubmit={submit}>
    <label for={fieldId}>{t('board_name')}</label>
    <input class="input" id={fieldId} required maxlength="80" bind:value={name} readonly={busy} />
    <button class="btn primary" type="submit" disabled={busy}>{t('setup_save')}</button>
    <button class="btn" type="button" disabled={busy} onclick={() => { edit = undefined }}>{t('cancel')}</button>
  </form>
  {#if error}
    <p role="alert">{translateError(error, language)}
      {#if error.request_id}<small>{t('request_id', error.request_id)}</small>{/if}
    </p>
  {/if}
{/if}

<style>
  .board-bar { margin-block-end: var(--space-3); }
</style>
