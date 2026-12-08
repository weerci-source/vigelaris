<script lang="ts">
  import CameraStatus from '../cameras/CameraStatus.svelte'
  import VideoPreview from './VideoPreview.svelte'
  import type { Language, Translate } from '../../core/i18n.js'
  import type { Camera } from '../../core/types.js'

  let { cameras, language, t }: { cameras: Camera[]; language: Language; t: Translate } = $props()
  const layouts = ['auto', '1', '4', '9', '16'] as const
  let layout: typeof layouts[number] = $state('auto')
  let page = $state(1)
  let capacity = $derived(layout === 'auto' ? Math.max(cameras.length, 1) : Number(layout))
  let pageCount = $derived(Math.max(1, Math.ceil(cameras.length / capacity)))
  let current = $derived(Math.min(page, pageCount))
  let visible = $derived(cameras.slice((current - 1) * capacity, current * capacity))
</script>

<div class="toolbar grid-toolbar">
  <label for="layout">{t('layout')}</label>
  <select id="layout" class="select" bind:value={layout} onchange={() => { page = 1 }}>
    {#each layouts as option}
      <option value={option}>{option === 'auto' ? t('layout_auto') : option}</option>
    {/each}
  </select>
</div>

<ul class="camera-grid" data-layout={layout}>
  {#each visible as camera (camera.id)}
    <li class="card camera-tile">
      {#if camera.synthetic_preview || camera.capabilities.live_video}
        <VideoPreview {camera} {language} {t} />
      {:else}
        <div class="preview">
          <span class="viewfinder" aria-hidden="true"></span>
          <span>{t(camera.capabilities.live_video ? 'video_unavailable' : 'mock_preview')}</span>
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
  .grid-toolbar { margin-block-end: var(--space-4); }
  .camera-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr));
    gap: var(--space-4);
    padding: 0;
    margin: 0;
    list-style: none;
  }
  .camera-grid[data-layout="1"] { grid-template-columns: 1fr; }
  .camera-grid[data-layout="4"] { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .camera-grid[data-layout="9"] { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .camera-grid[data-layout="16"] { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  .camera-tile { min-inline-size: 0; }
  .preview {
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--space-3);
    aspect-ratio: 16 / 9;
    min-block-size: 6rem;
    padding: var(--space-3);
    text-align: center;
    color: var(--color-preview-text);
    background:
      radial-gradient(ellipse at center, var(--color-preview-glow), transparent 75%),
      var(--color-preview);
    border-start-start-radius: inherit;
    border-start-end-radius: inherit;
    font-size: var(--font-small);
  }
  .viewfinder {
    inline-size: 2rem;
    block-size: 1.5rem;
    display: grid;
    place-items: center;
    border: 1px solid currentColor;
    border-radius: var(--radius-sm);
  }
  .viewfinder::after {
    content: '';
    inline-size: 0.6rem;
    aspect-ratio: 1;
    border: 1px solid currentColor;
    border-radius: 50%;
  }
  .tile-meta {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3);
  }
  .tile-meta h2 { font-size: var(--font-body); }
  .pagination { justify-content: center; margin-block-start: var(--space-4); }

  @media (max-width: 62rem) {
    .camera-grid[data-layout="9"], .camera-grid[data-layout="16"] {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (max-width: 35rem) {
    .camera-grid[data-layout] { grid-template-columns: 1fr; }
  }
</style>
