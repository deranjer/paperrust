<!-- One held page of a scan, larger (dialog of ScanPages). Arrow keys or buttons go through the pages.
     "Scan again" and "Remove" close it with the choice; ScanPages asks and does it. -->
<script lang="ts" module>
  /** `page`: HeldPage.id */
  export interface PageAction {
    action: 'rescan' | 'remove'
    page: number
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte'
  import { t } from '../../../lib/i18n'
  import type { ModalRef } from '../../../lib/modal.svelte'
  import D2Icon from '../../common/d2/D2Icon.svelte'
  import { pagePicture, type HeldPage } from './scan-api'

  /** `page`: id of the first one to show; `pages`: those that have a picture */
  let { modal, id, page, pages, total, editable }: {
    modal: ModalRef<PageAction>
    id: string
    page: number
    pages: (HeldPage & { number: number })[]
    total: number
    editable: boolean
  } = $props()

  let index = $state(untrack(() => Math.max(0, pages.findIndex((p) => p.id === page))))
  const current = $derived(pages[index])
  const label = $derived(t('scan.page_of', { PH: String(current.number), PH_1: String(total) }))

  function go(by: number) {
    index = Math.min(pages.length - 1, Math.max(0, index + by))
  }
  function keydown(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') go(-1)
    else if (e.key === 'ArrowRight') go(1)
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="modal-header">
  <h4 class="modal-title" aria-live="polite">{label}</h4>
  <button type="button" class="btn-close" aria-label={t('common.close')} onclick={() => modal.close()}></button>
</div>
<div class="modal-body text-center">
  <img src={pagePicture(id, current.id)} alt={label} />
</div>
{#if pages.length > 1 || (editable && current.single)}
  <div class="modal-footer">
    {#if editable && current.single}
      <div class="d-flex gap-2 me-auto">
        <button type="button" class="btn btn-sm btn-outline-secondary" id="scan-page-rescan" onclick={() => modal.close({ action: 'rescan', page: current.id })}>
          <D2Icon name="arrow-repeat" />{t('scan.rescan')}
        </button>
        <button type="button" class="btn btn-sm btn-outline-danger" id="scan-page-remove" onclick={() => modal.close({ action: 'remove', page: current.id })}>
          <D2Icon name="trash" />{t('scan.remove')}
        </button>
      </div>
    {/if}
    {#if pages.length > 1}
    <button type="button" class="btn btn-sm btn-outline-secondary" disabled={index === 0} onclick={() => go(-1)}>{t('common.previous')}</button>
    <button type="button" class="btn btn-sm btn-outline-secondary" disabled={index === pages.length - 1} onclick={() => go(1)}>{t('common.next')}</button>
    {/if}
  </div>
{/if}

<style>
  img {
    max-width: 100%;
    max-height: calc(100vh - 14rem);
    border: 1px solid var(--bs-border-color);
  }
</style>
