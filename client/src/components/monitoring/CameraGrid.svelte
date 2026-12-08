<script lang="ts">
  import CameraStatus from '../cameras/CameraStatus.svelte'
  import VideoPreview from './VideoPreview.svelte'
  import type { Language, Translate } from '../../core/i18n.js'
  import type { Camera } from '../../core/types.js'

  let { cameras, language, t, autoPlay = false }: {
    cameras: Camera[]; language: Language; t: Translate; autoPlay?: boolean
  } = $props()
  const layouts = ['auto', '1', '4', '9', '16'] as const
  let layout: typeof layouts[number] = $state('auto')
  let page = $state(1)
  let capacity = $derived(layout === 'auto'
    ? Math.max(autoPlay ? Math.min(cameras.length, 16) : cameras.length, 1) : Number(layout))
  let pageCount = $derived(Math.max(1, Math.ceil(cameras.length / capacity)))
  let current = $derived(Math.min(page, pageCount))
  let visible = $derived(cameras.slice((current - 1) * capacity, current * capacity))
</script>

<div class="grid-toolbar" role="group" aria-label={t('layout')}>
  {#each layouts as option}
    <button class="layout-button" type="button" aria-pressed={layout === option}
      aria-label={option === 'auto' ? t('layout_auto') : t('layout_count', option)}
      onclick={() => { layout = option; page = 1 }}>
      {option === 'auto' ? t('layout_auto') : option}
    </button>
  {/each}
</div>

<ul class="camera-grid" data-layout={layout}>
  {#each visible as camera (camera.id)}
    <li class="card camera-tile">
      {#if camera.synthetic_preview || camera.capabilities.live_video}
        <VideoPreview {camera} {language} {t} {autoPlay} />
      {:else}
        <div class="preview">
          <svg class="viewfinder" viewBox="0 0 320 180" preserveAspectRatio="none" aria-hidden="true">
            <path d="M1 1L60 40H260L319 1M1 179L60 130H260L319 179M60 40V130M260 40V130"/>
            <path class="screen" d="M108 60h104v63H108z"/>
            <path d="M115 144h90m-79 9h68"/>
          </svg>
          <span class="preview-caption">{t('mock_preview')}</span>
        </div>
      {/if}
      <div class="tile-meta">
        <h2>{camera.name}</h2>
        {#if !camera.capabilities.live_video}
          <CameraStatus state={camera.connection} {t} />
        {/if}
      </div>
    </li>
  {/each}
</ul>

{#if pageCount > 1}
  <div class="toolbar pagination">
    <button type="button" class="btn" disabled={current === 1} onclick={() => { page = current - 1 }}>
      {t('previous')}
    </button>
    <span role="status">{t('page_number', String(current), String(pageCount))}</span>
    <button type="button" class="btn" disabled={current === pageCount} onclick={() => { page = current + 1 }}>
      {t('next')}
    </button>
  </div>
{/if}

<style>
  .grid-toolbar { display: flex; justify-content: end; gap: var(--space-1); margin-block-end: var(--space-2); }
  .layout-button {
    min-inline-size: 2rem;
    min-block-size: 2.25rem;
    padding-inline: var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--color-muted);
  }
  .layout-button:hover { background: var(--color-hover); }
  .layout-button[aria-pressed='true'] {
    background: var(--color-control);
    border-color: var(--color-border);
    color: var(--color-text);
  }
  .camera-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 1fr));
    gap: var(--space-2);
    padding: 0;
    margin: 0;
    list-style: none;
  }
  .camera-grid[data-layout="1"] { grid-template-columns: 1fr; }
  .camera-grid[data-layout="4"] { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .camera-grid[data-layout="9"] { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .camera-grid[data-layout="16"] { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  .camera-tile { min-inline-size: 0; overflow: hidden; border-radius: var(--radius-md); }
  .preview {
    position: relative;
    aspect-ratio: 16 / 9;
    min-block-size: 4.5rem;
    color: var(--color-preview-text);
    background: var(--color-preview);
  }
  .viewfinder {
    inline-size: 100%;
    block-size: 100%;
    position: absolute;
    inset: 0;
    fill: none;
    stroke: var(--color-preview-text);
    opacity: .31;
    stroke-width: 1.5;
  }
  .viewfinder .screen { fill: var(--color-preview-glow); }
  .preview-caption {
    position: absolute;
    inset-block-end: var(--space-2);
    inset-inline-start: var(--space-2);
    background: var(--color-preview);
    padding: 2px var(--space-1);
    border-radius: var(--radius-sm);
    font-size: clamp(.65rem, 2.1vw, var(--font-small));
  }
  .tile-meta {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2);
    overflow-wrap: anywhere;
  }
  .tile-meta h2 { font-size: var(--font-body); }
  .pagination { justify-content: center; margin-block-start: var(--space-4); }

  @media (max-width: 62rem) {
    .camera-grid[data-layout="9"], .camera-grid[data-layout="16"] {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (max-width: 35rem) {
    .camera-grid[data-layout] { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .camera-grid[data-layout="1"] { grid-template-columns: 1fr; }
    .tile-meta h2 { font-size: var(--font-small); }
  }
</style>
