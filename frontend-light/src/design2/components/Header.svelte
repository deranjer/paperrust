<!-- Top bar, one surface with the sidebar: logo above the sidebar, collapse button where both meet,
     search/command palette (Ctrl+K; with AI on also "Ask question"), upload (with AI text recognition on: switch
     for the next uploads, field ai_ocr), background jobs, light/dark/system, tour (can be hidden in the settings), documentation,
     notifications.
     The user menu is at the bottom of the sidebar (UserMenu.svelte). -->
<script lang="ts">
  import type { Component } from 'svelte'
  import { withPrefix } from '../../lib/script-prefix'
  import { fullLocale, t } from '../../lib/i18n'
  import { session, SETTINGS_KEYS } from '../../stores/settings.svelte'
  import { toastService } from '../../stores/toasts.svelte'
  import { consumerStatus } from '../../stores/uploads.svelte'
  import { router } from '../../router.svelte'
  import { ui } from '../stores/ui.svelte'
  import { tourButtonOf } from '../lib/theme'
  import { SYMBOL } from '../lib/icons'
  import { jobs } from '../stores/jobs.svelte'
  import Icon from './Icon.svelte'
  import Menu from './Menu.svelte'
  import Pip from './Pip.svelte'
  import { aiStatus } from '../ai/status.svelte'

  let fileInput: HTMLInputElement
  let bellOpen = $state(false)
  const unread = $derived(toastService.toasts.filter((x) => !x.read).length)
  const busy = $derived(consumerStatus.getConsumerStatusNotCompleted().length)
  const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)
  const aiOn = $derived(!!session.get(SETTINGS_KEYS.AI_ENABLED))
  const tourButton = $derived(tourButtonOf(session.settings))
  const navLabel = $derived(ui.rail ? t('m.ui.expand_sidebar') : t('m.ui.collapse_sidebar'))

  // Background jobs: status pips on the button, list loaded on first use
  const canJobs = $derived(session.can('view', 'paperlesstask'))
  let jobsOpen = $state(false)
  let JobsMenu = $state<Component<{ onclose: () => void }> | null>(null)
  const jobsLabel = $derived.by(() => {
    if (jobs.failed) return `${t('m.jobs.title')}: ${t('m.jobs.load_failed')}`
    const parts = [jobs.active.length ? `${t('admin.tasks.in_progress')}: ${jobs.active.length}` : '', jobs.failureCount ? `${t('dialog.share_bundle.status_failed')}: ${jobs.failureCount}` : ''].filter(Boolean)
    return `${t('m.jobs.title')} – ${parts.join(', ') || t('m.jobs.none')}`
  })
  $effect(() => {
    if (canJobs) return jobs.start()
  })
  $effect(() => {
    void busy // an upload was handed over or finished
    jobs.poke()
  })
  async function toggleJobs() {
    jobsOpen = !jobsOpen
    if (jobsOpen && !JobsMenu) JobsMenu = (await Promise.all([import('./JobsMenu.svelte'), fullLocale()]))[0].default
  }

  function onFiles(e: Event) {
    const input = e.target as HTMLInputElement
    const files = Array.from(input.files ?? [])
    input.value = ''
    if (files.length) consumerStatus.uploadFiles(files)
  }
  const docsLabel = `${t('common.documentation')} (${t('m.ui.new_tab')})`
</script>

<header class="hdr">
  {#if ui.mobile}
    <button class="d2-btn ghost icon" aria-label={t('m.ui.open_navigation')} title={t('m.ui.open_navigation')} aria-expanded={ui.navOpen} onclick={() => (ui.navOpen = !ui.navOpen)}><Icon name="list" size="1.25rem" /></button>
  {/if}
  <a class="brand" href={router.href('dashboard')} aria-label={t('m.ui.paperrust_overview')}>
    <svg viewBox="0 0 120 140" aria-hidden="true">
      <path d="M24 12 H80 L104 36 V122 Q104 128 98 128 H30 Q24 128 24 122 V18 Q24 12 30 12 Z" fill="none" stroke="currentColor" stroke-width="9" stroke-linejoin="round" />
      <path d="M80 12 V30 Q80 36 86 36 H104 Z" fill="currentColor" stroke="currentColor" stroke-width="7" stroke-linejoin="round" />
      <rect x="38" y="56" width="50" height="9" rx="4.5" fill="currentColor" />
      <rect x="38" y="76" width="38" height="9" rx="4.5" fill="currentColor" />
      <rect x="38" y="96" width="46" height="9" rx="4.5" fill="currentColor" />
    </svg>
    {#if !ui.mobile && !ui.rail}<span>PaperRust</span>{/if}
  </a>
  {#if !ui.mobile}
    <button class="d2-btn ghost icon" type="button" id="d2-nav-toggle" aria-expanded={!ui.rail} aria-controls="d2-nav" aria-label={navLabel} title={navLabel} onclick={() => ui.toggleNav()}><Icon name="layout-sidebar" size="1.125rem" /></button>
  {/if}

  <button class="search" id="d2-search" onclick={() => ui.openPalette()} aria-keyshortcuts="Control+K" aria-label={t('m.ui.search_run_command')}>
    <Icon name="search" />
    <span class="ph">{ui.mobile ? t('common.search') : aiOn ? t('m.ui.search_documents_commands_ask') : t('m.ui.search_documents_commands')}</span>
    {#if !ui.mobile}<span class="d2-kbd">{isMac ? '⌘' : 'Ctrl'}</span><span class="d2-kbd">K</span>{/if}
  </button>

  <div class="actions">
    <input id="d2-upload-input" type="file" multiple class="d2-sr" tabindex="-1" aria-hidden="true" bind:this={fileInput} onchange={onFiles} />
    <button class="d2-btn primary" id="d2-upload" onclick={() => fileInput.click()} aria-keyshortcuts="u" title={consumerStatus.folder ? t('m.folders.upload_into', { PH: consumerStatus.folder.name }) : undefined}>
      <Icon name="cloud-arrow-up" />{#if !ui.mobile}<span>{t('common.upload')}</span>{/if}
      {#if busy}<span class="d2-badge" aria-label={t('m.ui.in_progress', { PH: busy })}>{busy}</span>{/if}
    </button>
    {#if aiStatus.vision}
      <button class="d2-btn ghost icon {consumerStatus.aiOcr ? 'on' : ''}" id="d2-upload-ai-ocr" aria-pressed={consumerStatus.aiOcr} aria-label={t('ui.use_ai_ocr')} title="{t('ui.use_ai_ocr')}: {t('ui.ai_ocr_upload_hint')} {t('ui.ai_ocr_hint')}" onclick={() => (consumerStatus.aiOcr = !consumerStatus.aiOcr)}><Icon name="stars" /></button>
    {/if}

    {#if canJobs}
      <div class="pop">
        <button class="d2-btn ghost icon" type="button" id="d2-jobs" aria-haspopup="menu" aria-expanded={jobsOpen} aria-label={jobsLabel} title={jobsLabel} onclick={toggleJobs}>
          <Icon name={SYMBOL.tasks} size="1.125rem" />
          {#if jobs.pips.length}<span class="pips">{#each jobs.pips as s (s)}<span class="pip"><Pip state={s} /></span>{/each}</span>{/if}
        </button>
        {#if jobsOpen && JobsMenu}<JobsMenu onclose={() => (jobsOpen = false)} />{/if}
      </div>
    {/if}

    {#if !ui.mobile}
      <button class="d2-btn ghost icon" type="button" id="d2-theme" aria-label={ui.themeLabel} title={ui.themeLabel} onclick={() => ui.cycleTheme()}><Icon name={ui.themeIcon} size="1.125rem" /></button>
      {#if tourButton}
        <button class="d2-btn ghost icon" type="button" id="d2-tour-button" aria-label={t('m.tour.start')} title={t('m.tour.start')} onclick={() => dispatchEvent(new Event('pr:start-tour'))}><Icon name="signpost" size="1.125rem" /></button>
      {/if}
      <a class="d2-btn ghost icon" id="d2-docs" href={withPrefix('/rs/docs/README.md')} target="_blank" rel="noopener" aria-label={docsLabel} title={docsLabel}><Icon name="question-circle" size="1.125rem" /></a>
    {/if}

    <div class="pop">
      <button class="d2-btn ghost icon" id="d2-bell" aria-label={t('common.notifications')} title={t('common.notifications')} aria-expanded={bellOpen} onclick={() => { bellOpen = !bellOpen; if (bellOpen) toastService.markAllRead() }}>
        <Icon name="bell" size="1.125rem" />
        {#if unread}<span class="dot" aria-hidden="true">{unread}</span>{/if}
      </button>
      {#if bellOpen}
        <Menu onclose={() => (bellOpen = false)} label={t('common.notifications')} width="340px">
          <div class="d2-menu-label">{t('common.notifications')}</div>
          {#each toastService.toasts.slice(0, 8) as n (n.id)}
            <div class="note" class:err={n.level === 'error'}>
              <p>{n.content}</p>
              {#if n.action && n.actionName}
                <button class="d2-btn sm" onclick={() => { n.action?.(); bellOpen = false }}>{n.actionName}</button>
              {/if}
            </div>
          {:else}
            <p class="d2-muted none">{t('common.no_notifications')}</p>
          {/each}
          {#if toastService.toasts.length}
            <div class="d2-menu-sep"></div>
            <button class="d2-menu-item" onclick={() => toastService.clearToasts()}><Icon name="x-circle" />{t('common.dismiss_all')}</button>
          {/if}
        </Menu>
      {/if}
    </div>
  </div>
</header>

<style>
  .hdr {
    display: flex;
    align-items: center;
    gap: var(--d2-s3);
    padding: 0 var(--d2-s3) 0 0;
    background: var(--d2-frame);
    min-width: 0;
    z-index: 20;
  }
  /* an open menu lies above the notifications (App.svelte) */
  .hdr:has(:global(.d2-menu)) {
    z-index: 85;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: var(--d2-s2);
    /* as wide as the sidebar: the collapse button starts where sidebar and top bar meet */
    width: calc(var(--d2-nav-w) - var(--d2-s3));
    padding-left: var(--d2-s4);
    overflow: hidden;
    flex: none;
    color: var(--d2-text);
    font-size: var(--d2-fs-lg);
    font-weight: 700;
    letter-spacing: -0.01em;
    text-decoration: none;
  }
  :global(.compact) .brand {
    justify-content: center;
    width: calc(var(--d2-rail-w) - var(--d2-s3));
    padding-left: var(--d2-s3);
  }
  :global(.mobile) .hdr {
    padding-left: var(--d2-s3);
  }
  :global(.mobile) .brand {
    width: auto;
    padding-left: 0;
  }
  .brand svg {
    width: 22px;
    height: 26px;
    flex: none;
    color: var(--d2-accent);
  }
  .search {
    display: flex;
    align-items: center;
    gap: var(--d2-s2);
    flex: 1 1 auto;
    max-width: 560px;
    min-width: 0;
    height: 34px;
    padding: 0 var(--d2-s3);
    border: 1px solid var(--d2-frame-border);
    border-radius: var(--d2-r2);
    background: var(--d2-surface);
    color: var(--d2-text-3);
    cursor: text;
    text-align: left;
  }
  .search:hover {
    border-color: var(--d2-border-strong);
  }
  .ph {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--d2-s2);
    margin-left: auto;
    flex: none;
  }
  .pop {
    position: relative;
  }
  .dot {
    position: absolute;
    top: 2px;
    right: 0;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--d2-text-2);
    color: var(--d2-surface);
    font-size: 10px;
    font-weight: 700;
    line-height: 16px;
  }
  .pips {
    position: absolute;
    top: -1px;
    right: 1px;
    display: flex;
  }
  /* ring in the color of the bar sets the pip off from the icon and from the other pip */
  .pip {
    border: 2px solid var(--d2-frame);
    border-radius: 50%;
    background: var(--d2-frame);
  }
  .note {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: var(--d2-s2);
    border-radius: var(--d2-r1);
    font-size: var(--d2-fs-sm);
  }
  .note + .note {
    border-top: 1px solid var(--d2-border);
  }
  .note.err p {
    color: var(--d2-danger);
  }
  .none {
    padding: var(--d2-s2);
    font-size: var(--d2-fs-sm);
  }
</style>
