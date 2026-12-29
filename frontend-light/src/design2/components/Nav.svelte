<!-- Sidebar, one surface with the top bar (docs/DESIGN2.md §3–4): home, inbox, all documents, AI assistant (only
     with AI on), automation, saved views ("in sidebar"), attributes (group that opens: tags, correspondents …),
     at the bottom administration, user menu and settings. No quick filters.
     ≥ 1100 px with labels (collapse button in the top bar; width adjustable at the edge, both stored per browser),
     768–1099 px as icon bar, < 768 px as drawer. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { t } from '../../lib/i18n'
  import { router } from '../../router.svelte'
  import { data } from '../../stores/data.svelte'
  import { session, SETTINGS_KEYS } from '../../stores/settings.svelte'
  import { consumerStatus } from '../../stores/uploads.svelte'
  import { ui } from '../stores/ui.svelte'
  import { counts } from '../stores/counts.svelte'
  import { aiStatus } from '../ai/status.svelte'
  import { stateFromQuery } from '../lib/filters'
  import Icon from './Icon.svelte'
  import UserMenu from './UserMenu.svelte'
  import { NAV_WIDTH } from '../lib/navrail'
  import { ATTRIBUTES, isAttributesRoute } from '../manage/sections'
  import { SYMBOL } from '../lib/icons'
  import { foldersEnabled } from '../api/folders'

  const rail = $derived(ui.rail)
  const isActive = (p: string) => router.path === p || router.path.startsWith(p + '/')
  const inList = $derived(router.path === 'documents' || /^documents\/\d+/.test(router.path))
  const listRules = $derived(inList ? stateFromQuery(router.query).rules : null)
  const manageActive = $derived(/^(savedviews|workflows|mail|usersgroups|roles|config|settings\/system|tasks|logs|trash|tools|protection|share-links)(\/|$)/.test(router.path))
  // same permissions as the areas in manage/sections.ts (administrators always see something)
  const MANAGE_TYPES = ['savedview', 'sharelink', 'document', 'workflow', 'mailaccount', 'paperlesstask']
  const canAutomation = $derived(session.can('view', 'workflow') || (aiStatus.enabled && session.can('view', 'document')))
  const aiOn = $derived(aiStatus.enabled || !!session.get(SETTINGS_KEYS.AI_ENABLED))
  // folder view (optional, Settings → Appearance): own nav item only when switched on
  const foldersOn = $derived(foldersEnabled(session.settings) && session.can('view', 'document'))
  const canManage = $derived(session.isAdmin || MANAGE_TYPES.some((p) => session.can('view', p)))

  const attributes = $derived(ATTRIBUTES.filter((a) => session.can('view', a.perm)))
  const attributesActive = $derived(isAttributesRoute(router.path))

  // Width: drag the edge, or arrow keys on it; double click = default
  let dragging = $state(false)
  function dragStart(e: PointerEvent) {
    if (e.button !== 0) return
    e.preventDefault()
    const grip = e.currentTarget as HTMLElement
    const offset = ui.navWidth - e.clientX
    grip.setPointerCapture(e.pointerId)
    dragging = true
    const move = (m: PointerEvent) => ui.setNavWidth(m.clientX + offset, false)
    const end = () => {
      dragging = false
      grip.removeEventListener('pointermove', move)
      grip.removeEventListener('lostpointercapture', end)
      ui.setNavWidth(ui.navWidth)
    }
    grip.addEventListener('pointermove', move)
    grip.addEventListener('lostpointercapture', end)
  }
  function gripKey(e: KeyboardEvent) {
    const to = { ArrowLeft: ui.navWidth - 16, ArrowRight: ui.navWidth + 16, Home: NAV_WIDTH.min, End: NAV_WIDTH.max }[e.key]
    if (to === undefined) return
    e.preventDefault()
    e.stopPropagation()
    ui.setNavWidth(to)
  }

  onMount(() => {
    counts.refresh()
    aiStatus.refresh()
    return consumerStatus.onDocumentConsumptionFinished(() => {
      counts.refresh()
      aiStatus.refresh()
    })
  })
  $effect(() => {
    void router.path
    if (ui.mobile) ui.navOpen = false
  })
</script>

{#snippet item(href: string, icon: string, label: string, active: boolean, count: number | null, id: string)}
  <a class="it" class:active {href} aria-current={active ? 'page' : undefined} title={rail ? label : undefined} aria-label={rail ? label : undefined} id={id || undefined}>
    <Icon name={icon} size="1rem" />
    {#if !rail}<span class="lbl">{label}</span>{/if}
    {#if count !== null && !rail}<span class="cnt">{count}</span>{/if}
  </a>
{/snippet}

{#if ui.mobile && ui.navOpen}
  <div class="scrim" role="presentation" onclick={() => (ui.navOpen = false)}></div>
{/if}
<nav class="nav" id="d2-nav" class:rail class:drawer={ui.mobile} class:open={ui.navOpen} aria-label={t('m.ui.main_navigation')}>
  <div class="d2-scroll inner">
    <ul>
      <li>{@render item(router.href('dashboard'), 'grid-1x2', t('common.dashboard'), router.path === 'dashboard', null, 'd2-nav-overview')}</li>
      <li>{@render item(router.href('inbox'), 'inbox', t('common.inbox'), router.path === 'inbox', counts.inbox, 'd2-nav-inbox')}</li>
      <li>{@render item(router.href('documents'), 'files', t('common.all_documents'), inList && (!listRules || listRules.length === 0), counts.all, 'd2-nav-documents')}</li>
      {#if foldersOn}<li>{@render item(router.href('folders/unsorted'), 'folder2', t('m.folders.title'), isActive('folders'), null, 'd2-nav-folders')}</li>{/if}
      {#if aiOn}<li>{@render item(router.href('assistant'), 'stars', t('m.ui.ai_assistant'), router.path === 'assistant', null, 'd2-nav-assistant')}</li>{/if}
      <!-- "Automation" area (workflows, email fetching, AI review list – docs/WORKFLOWS-NEU.md topic 10 B); counter = open AI suggestions -->
      {#if canAutomation}<li>{@render item(router.href('automation/workflows'), SYMBOL.workflow, t('m.auto.title'), isActive('automation'), aiStatus.enabled ? aiStatus.pending : null, 'd2-nav-automation')}</li>{/if}
    </ul>

    {#if data.sidebarViews.length}
      {#if !rail}<h2 class="sec">{t('common.views')}</h2>{:else}<hr />{/if}
      <ul id="d2-nav-views">
        {#each data.sidebarViews as v (v.id)}
          <li>{@render item(router.href('view/' + v.id), 'bookmark', v.name, router.path === 'view/' + v.id, data.viewCounts[v.id] ?? null, '')}</li>
        {/each}
      </ul>
    {/if}

    {#if attributes.length}
      <hr />
      <ul>
        {#if rail}
          <li>{@render item(router.href(attributes[0].path), 'layers', t('common.attributes'), attributesActive, null, 'd2-nav-attributes')}</li>
        {:else}
          <li>
            <button class="it toggle" class:active={attributesActive && !ui.attributesOpen} type="button" id="d2-nav-attributes" aria-expanded={ui.attributesOpen} aria-controls="d2-nav-attributes-list" onclick={() => ui.toggleAttributes()}>
              <Icon name="layers" size="1rem" />
              <span class="lbl">{t('common.attributes')}</span>
              <Icon name={ui.attributesOpen ? 'chevron-down' : 'chevron-right'} size="0.75rem" />
            </button>
            {#if ui.attributesOpen}
              <ul class="children" id="d2-nav-attributes-list" aria-labelledby="d2-nav-attributes">
                {#each attributes as a (a.path)}
                  <li>{@render item(router.href(a.path), a.icon, t(a.label), router.path === a.path, null, 'd2-nav-' + a.path.replace('/', '-'))}</li>
                {/each}
              </ul>
            {/if}
          </li>
        {/if}
      </ul>
    {/if}
  </div>
  <div class="bottom">
    {#if canManage}<div class="manage">{@render item(router.href('savedviews'), SYMBOL.management, t('common.management'), manageActive, null, 'd2-nav-manage')}</div>{/if}
    <UserMenu />
    <a class="d2-btn ghost icon" class:active={isActive('settings')} href={router.href('settings')} aria-current={isActive('settings') ? 'page' : undefined} aria-label={t('common.settings')} title={t('common.settings')} id="d2-nav-settings"><Icon name="gear" size="1.125rem" /></a>
  </div>
  {#if !ui.mobile && !rail}
    <!-- A focusable separator is the ARIA pattern for an adjustable splitter -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div class="grip" class:dragging id="d2-nav-resize" role="separator" tabindex="0" aria-orientation="vertical" aria-controls="d2-nav" aria-label={t('m.ui.resize_sidebar')} title={t('m.ui.resize_sidebar')} aria-valuemin={NAV_WIDTH.min} aria-valuemax={NAV_WIDTH.max} aria-valuenow={ui.navWidth} onpointerdown={dragStart} ondblclick={() => ui.setNavWidth(NAV_WIDTH.default)} onkeydown={gripKey}></div>
  {/if}
</nav>

<style>
  .nav {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--d2-bg);
  }
  .inner {
    flex: 1;
    padding: var(--d2-s3) var(--d2-s2);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .bottom {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--d2-s1);
    padding: var(--d2-s2);
    border-top: 1px solid var(--d2-border);
  }
  .rail .bottom {
    flex-flow: column;
  }
  .manage {
    flex: 0 0 100%;
    min-width: 0;
  }
  .rail .manage {
    flex: none;
    width: 100%;
  }
  .bottom .active {
    background: var(--d2-accent-soft);
    color: var(--d2-accent-text);
  }
  .children {
    margin: 2px 0 0 var(--d2-s4);
    padding-left: var(--d2-s1);
    border-left: 1px solid var(--d2-border);
  }
  .grip {
    position: absolute;
    top: 0;
    bottom: 0;
    right: -4px;
    z-index: 10;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
  }
  .grip::after {
    content: '';
    position: absolute;
    inset: 0 3px;
  }
  .grip:hover::after,
  .grip:focus-visible::after,
  .grip.dragging::after {
    background: var(--d2-accent);
  }
  .grip:focus-visible {
    outline: none;
  }
  .sec {
    margin: var(--d2-s4) var(--d2-s2) var(--d2-s1);
    color: var(--d2-text-3);
    font-size: var(--d2-fs-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  hr {
    margin: var(--d2-s2);
    border: 0;
    border-top: 1px solid var(--d2-border);
  }
  .it {
    display: flex;
    align-items: center;
    gap: var(--d2-s3);
    height: var(--d2-item-h);
    padding: 0 var(--d2-s2) 0 var(--d2-s3);
    border-radius: var(--d2-r1);
    color: var(--d2-text-2);
    font-weight: 500;
    text-decoration: none;
  }
  .toggle {
    width: 100%;
    border: 0;
    background: none;
    cursor: pointer;
    font: inherit;
    text-align: left;
  }
  .it:hover {
    background: var(--d2-surface-2);
    color: var(--d2-text);
  }
  .it.active {
    background: var(--d2-accent-soft);
    color: var(--d2-accent-text);
    font-weight: 600;
  }
  .lbl {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cnt {
    color: var(--d2-text-3);
    font-size: var(--d2-fs-xs);
    font-variant-numeric: tabular-nums;
  }
  .rail .it {
    justify-content: center;
    padding: 0;
    height: 40px;
  }
  .drawer {
    position: fixed;
    top: var(--d2-header-h);
    bottom: 0;
    left: 0;
    z-index: 50;
    width: min(300px, 86vw);
    transform: translateX(-100%);
    transition: transform 0.18s ease;
    background: var(--d2-surface);
    box-shadow: var(--d2-shadow-2);
    visibility: hidden;
  }
  .drawer.open {
    transform: none;
    visibility: visible;
  }
  .scrim {
    position: fixed;
    inset: var(--d2-header-h) 0 0 0;
    z-index: 49;
    background: var(--d2-overlay);
  }
</style>
