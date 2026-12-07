<script lang="ts">
  let { title, detail, cancel, confirm, busy, onconfirm, onclose }: {
    title: string
    detail: string
    cancel: string
    confirm: string
    busy: boolean
    onconfirm: () => void
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  const headingId = $props.id()

  $effect(() => {
    dialog.showModal()
    return () => {
      if (dialog.open) dialog.close()
    }
  })
</script>

<dialog
  bind:this={dialog}
  aria-labelledby={headingId}
  onclose={onclose}
  oncancel={(event) => { if (busy) event.preventDefault() }}
>
  <h2 id={headingId}>{title}</h2>
  <p>{detail}</p>
  <div class="toolbar">
    <button class="btn" type="button" disabled={busy} onclick={() => dialog.close()}>{cancel}</button>
    <button class="btn danger" type="button" disabled={busy} onclick={onconfirm}>{confirm}</button>
  </div>
</dialog>

<style>
  dialog {
    inline-size: min(calc(100% - var(--space-6)), 29rem);
    max-block-size: calc(100dvh - var(--space-6));
    padding: var(--space-5);
    color: var(--color-text);
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-flyout);
  }
  dialog::backdrop { background: var(--color-scrim); }
  p { margin-block: var(--space-3) var(--space-5); }
  .toolbar { justify-content: flex-end; }
</style>
