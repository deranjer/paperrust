<!-- The pages a scan job holds, as a grid of small pictures; a click shows a page larger. -->
<script lang="ts">
  import { t } from '../../../lib/i18n'
  import { modals } from '../../../lib/modal.svelte'
  import PageView from './PageView.svelte'
  import { pagePicture, type ScanJob } from './scan-api'

  let { job }: { job: ScanJob } = $props()

  /** pages without a picture (the scanner delivered a PDF, the server is short of memory) */
  let missing = $state<Record<number, boolean>>({})
  // while an additional page is scanned, `pages` already counts it; it shows up as a placeholder
  const numbers = $derived(Array.from({ length: Math.max(job.pages, job.previews) }, (_, i) => i + 1))
  const label = (n: number) => t('scan.page_of', { PH: String(n), PH_1: String(numbers.length) })

  function open(n: number) {
    modals.open(PageView, { id: job.id, page: n, pages: numbers.filter((x) => x <= job.previews && !missing[x]), total: numbers.length }, { size: 'lg' })
  }
</script>

<ul class="scan-pages list-unstyled mb-3">
  {#each numbers as n (n)}
    <li>
      {#if n <= job.previews && !missing[n]}
        <button type="button" class="tile" aria-label={label(n)} title={label(n)} onclick={() => open(n)}>
          <img src={pagePicture(job.id, n)} alt="" onerror={() => (missing[n] = true)} />
        </button>
      {:else}
        <div class="tile" role="img" aria-label={label(n)}>
          {#if n > job.previews}<span class="spinner-border spinner-border-sm text-muted" aria-hidden="true"></span>{/if}
        </div>
      {/if}
      <span class="small text-muted" aria-hidden="true">{n}</span>
    </li>
  {/each}
</ul>

<style>
  .scan-pages {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(5rem, 1fr));
    gap: 0.75rem;
    max-height: 24rem;
    overflow-y: auto;
    padding: 3px;
  }
  li {
    text-align: center;
  }
  .tile {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 1 / 1.414;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--bs-border-color);
    border-radius: 0.375rem;
    background: var(--bs-tertiary-bg);
  }
  button.tile:hover {
    border-color: var(--bs-primary);
  }
  button.tile:focus-visible {
    outline: 2px solid var(--bs-primary);
    outline-offset: 1px;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
</style>
