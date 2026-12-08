<script lang="ts">
  let { name }: { name: string } = $props()
</script>

<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if name === 'monitoring'}
    <rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/>
    <rect x="4" y="14" width="6" height="6" rx="1"/><rect x="14" y="14" width="6" height="6" rx="1"/>
  {:else if name === 'cameras'}
    <path d="M3 9a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM17 11l4-3v8l-4-3"/>
  {:else if name === 'archive'}
    <path d="M3 11a9 9 0 1 1 2 7M3 5v6h6M12 7v5l3 2"/>
  {:else if name === 'recording'}
    <circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3" fill="currentColor"/>
  {:else if name === 'diagnostics'}
    <rect x="4" y="4" width="16" height="16" rx="2"/><path d="m6 13 3-3 3 4 3-5 3 3"/>
  {:else}
    <path d="M9 5l1-2h4l1 2 2 1 2-.2 2 3.4-1.2 1.8v2l1.2 1.8-2 3.4-2-.2-2 1-1 2h-4l-1-2-2-1-2 .2-2-3.4 1.2-1.8v-2L3 9.2l2-3.4L7 6z"/>
    <circle cx="12" cy="12" r="3"/>
  {/if}
</svg>

<style>
  svg { inline-size: 1.15rem; block-size: 1.15rem; flex: none; }
</style>
