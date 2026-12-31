<!-- One held page of a scan, larger (dialog of ScanPages). Arrow keys or buttons go through the pages. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { t } from '../../../lib/i18n'
  import type { ModalRef } from '../../../lib/modal.svelte'
  import { pagePicture } from './scan-api'

  /** `pages`: numbers of the pages that have a picture */
  let { modal, id, page, pages, total }: { modal: ModalRef; id: string; page: number; pages: number[]; total: number } = $props()

  let index = $state(untrack(() => Math.max(0, pages.indexOf(page))))
  const current = $derived(pages[index])
  const label = $derived(t('scan.page_of', { PH: String(current), PH_1: String(total) }))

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
  <img src={pagePicture(id, current)} alt={label} />
</div>
{#if pages.length > 1}
  <div class="modal-footer">
    <button type="button" class="btn btn-sm btn-outline-secondary" disabled={index === 0} onclick={() => go(-1)}>{t('common.previous')}</button>
    <button type="button" class="btn btn-sm btn-outline-secondary" disabled={index === pages.length - 1} onclick={() => go(1)}>{t('common.next')}</button>
  </div>
{/if}

<style>
  img {
    max-width: 100%;
    max-height: calc(100vh - 14rem);
    border: 1px solid var(--bs-border-color);
  }
</style>
