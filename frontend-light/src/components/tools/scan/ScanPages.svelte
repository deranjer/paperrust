<!-- The pages a scan job holds, as a grid of small pictures; a click shows a page larger. While the job
     waits, each page can be scanned again or removed (here or in the larger view). -->
<script lang="ts">
  import { t } from '../../../lib/i18n'
  import { modals } from '../../../lib/modal.svelte'
  import { icon } from '../../common/bootstrap-icon/icon'
  import ConfirmDialog from '../../common/confirm-dialog/ConfirmDialog.svelte'
  import PageView, { type PageAction } from './PageView.svelte'
  import { pagePicture, type HeldPage, type ScanJob } from './scan-api'

  let { job, disabled = false, onrescan, onremove }: {
    job: ScanJob
    disabled?: boolean
    onrescan?: (page: number) => void
    onremove?: (page: number) => void
  } = $props()

  /** pictures that could not be loaded, by page id */
  let missing = $state<Record<number, boolean>>({})
  const total = $derived(Math.max(job.pages, job.held.length))
  /** pages of the running scan, not kept yet */
  const coming = $derived(Array.from({ length: total - job.held.length }, (_, i) => job.held.length + i + 1))
  const editable = $derived(job.state === 'waiting' && !!onrescan && !!onremove)
  const label = (n: number) => t('scan.page_of', { PH: String(n), PH_1: String(total) })
  const shown = (h: HeldPage) => h.preview === 'ready' && !missing[h.id]

  async function open(page: number) {
    const pages = job.held.map((h, i) => ({ ...h, number: i + 1 })).filter(shown)
    const done = await modals.open<PageAction>(PageView, { id: job.id, page, pages, total, editable }, { size: 'lg' }).result
    if (done) ask(done.action, done.page)
  }

  async function ask(action: PageAction['action'], page: number) {
    const PH = String(job.held.findIndex((h) => h.id === page) + 1)
    if (PH === '0') return
    const texts =
      action === 'rescan'
        ? { title: t('scan.rescan_page', { PH }), message: t('scan.rescan_hint'), btnCaption: t('scan.rescan') }
        : {
            title: t('scan.remove_page', { PH }),
            message: t(job.held.length > 1 ? 'scan.remove_hint' : 'scan.remove_last'),
            btnCaption: t('scan.remove'),
            btnClass: 'btn-danger',
          }
    if ((await modals.open<string>(ConfirmDialog, texts).result) !== 'confirm') return
    if (action === 'rescan') onrescan?.(page)
    else onremove?.(page)
  }
</script>

<ul class="scan-pages list-unstyled mb-3">
  {#each job.held as h, i (h.id)}
    {@const n = i + 1}
    <li>
      {#if job.rescanning === h.id}
        <div class="tile" role="img" aria-label={label(n)}><span class="spinner-border spinner-border-sm text-muted" aria-hidden="true"></span></div>
      {:else if shown(h)}
        <button type="button" class="tile" aria-label={label(n)} title={label(n)} onclick={() => open(h.id)}>
          <img src={pagePicture(job.id, h.id)} alt="" onerror={() => (missing[h.id] = true)} />
        </button>
      {:else}
        <div class="tile" role="img" aria-label={label(n)}>
          {#if h.preview === 'pending'}<span class="spinner-border spinner-border-sm text-muted" aria-hidden="true"></span>{/if}
        </div>
      {/if}
      <div class="foot">
        {#if editable && h.single}
          <button type="button" class="act rescan" {disabled} aria-label={t('scan.rescan_page', { PH: String(n) })} title={t('scan.rescan_page', { PH: String(n) })} onclick={() => ask('rescan', h.id)}>
            <pngx-bs-icon name="arrow-repeat">{@html icon('arrow-repeat')}</pngx-bs-icon>
          </button>
        {/if}
        <span class="small text-muted" aria-hidden="true">{n}</span>
        {#if editable && h.single}
          <button type="button" class="act remove" {disabled} aria-label={t('scan.remove_page', { PH: String(n) })} title={t('scan.remove_page', { PH: String(n) })} onclick={() => ask('remove', h.id)}>
            <pngx-bs-icon name="trash">{@html icon('trash')}</pngx-bs-icon>
          </button>
        {/if}
      </div>
    </li>
  {/each}
  {#each coming as n (n)}
    <li>
      <div class="tile" role="img" aria-label={label(n)}><span class="spinner-border spinner-border-sm text-muted" aria-hidden="true"></span></div>
      <div class="foot"><span class="small text-muted" aria-hidden="true">{n}</span></div>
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
  .foot {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 2rem;
  }
  .foot span {
    flex: 1;
    text-align: center;
  }
  .act {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    padding: 0;
    border: 0;
    border-radius: 0.375rem;
    background: none;
    color: var(--bs-secondary-color);
  }
  .act:hover {
    background: var(--bs-tertiary-bg);
    color: var(--bs-body-color);
  }
  .act.remove:hover {
    color: var(--bs-danger);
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
  button:focus-visible {
    outline: 2px solid var(--bs-primary);
    outline-offset: 1px;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
</style>
