<script lang="ts">

  let { message, detail, dismissal }: {
    message?: string
    detail?: string
    dismissal?: { label: string; action: () => void }
  } = $props()
</script>

<div class="notification-center" class:alert={message}>
  <div role="alert">
    {#if message}
      <p>{message}</p>
      {#if detail}<small>{detail}</small>{/if}
    {/if}
  </div>
  {#if message && dismissal}
    <button class="btn" type="button" onclick={dismissal.action}>{dismissal.label}</button>
  {/if}
</div>

<style>
  .notification-center.alert {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
  }
  p { color: var(--color-danger); }
</style>
