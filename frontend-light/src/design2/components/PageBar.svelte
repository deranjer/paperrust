<!-- Title bar of a page: name, then a question mark (help) and/or a short subtitle, page-wide actions on the right,
     a line below. Stays in place, only the content below it scrolls. Filters and paging of a list belong below the
     bar. Actions: d2-btn sm, the one main action primary (docs/DESIGN2.md §2). -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { t } from '../../lib/i18n'
  import { docsUrl } from '../../lib/docs-url'
  import Icon from './Icon.svelte'
  import NewTab from './NewTab.svelte'
  let {
    title,
    subtitle = undefined,
    info = undefined,
    infoLink = undefined,
    loading = false,
    extra = undefined,
    children = undefined,
  }: {
    title: string
    subtitle?: string
    /** Help text (HTML from the language file) */
    info?: string
    infoLink?: string
    loading?: boolean
    /** next to the name, e.g. a switch between two lists */
    extra?: Snippet
    children?: Snippet
  } = $props()

  const uid = $props.id()
  let open = $state(false)
  let help = $state<HTMLElement>()
  let trigger = $state<HTMLButtonElement>()
  // other page in the same bar
  $effect(() => {
    void title
    open = false
  })
  $effect(() => {
    if (!open) return
    const down = (e: PointerEvent) => {
      if (!help?.contains(e.target as Node)) open = false
    }
    document.addEventListener('pointerdown', down, true)
    return () => document.removeEventListener('pointerdown', down, true)
  })
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !open) return
    e.preventDefault()
    e.stopPropagation()
    open = false
    trigger?.focus()
  }
</script>

<header class="d2-pane-head d2-pagebar">
  <h1>{title}</h1>
  {#if info}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span class="help" bind:this={help} {onkeydown}>
      <button type="button" class="d2-btn ghost sm icon" bind:this={trigger} title={t('common.whats')} aria-label={t('common.whats')} aria-expanded={open} aria-controls={open ? `${uid}-help` : undefined} onclick={() => (open = !open)}><Icon name="question-circle" /></button>
      {#if open}
        <div class="pop" id="{uid}-help" role="note">
          <p>{@html info}</p>
          {#if infoLink}<a href={docsUrl(infoLink)} target="_blank" rel="noopener noreferrer">{t('common.read_more')}<NewTab /></a>{/if}
        </div>
      {/if}
    </span>
  {/if}
  {#if subtitle}<span class="sub" title={subtitle}>{subtitle}</span>{/if}
  {@render extra?.()}
  {#if loading}<span class="spin" role="status"><span class="d2-sr">{t('common.loading')}</span></span>{/if}
  {#if children}<div class="acts">{@render children()}</div>{/if}
</header>

<style>
  .d2-pagebar {
    position: relative;
    z-index: 5; /* help and menus above the content */
    flex-wrap: wrap;
    background: var(--d2-surface);
  }
  h1 {
    min-width: 0;
  }
  .help {
    position: relative;
    display: inline-flex;
    margin-left: calc(-1 * var(--d2-s1));
    color: var(--d2-text-3);
  }
  .help .d2-btn {
    color: inherit;
  }
  .pop {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 40;
    width: min(340px, 70vw);
    padding: var(--d2-s3);
    border: 1px solid var(--d2-border);
    border-radius: var(--d2-r2);
    background: var(--d2-surface);
    box-shadow: var(--d2-shadow-2);
    color: var(--d2-text);
    font-size: var(--d2-fs-sm);
  }
  .pop a {
    display: inline-block;
    margin-top: var(--d2-s2);
  }
  .sub {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--d2-text-3);
    font-size: var(--d2-fs-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--d2-s2);
    margin-left: auto;
  }
  .spin {
    width: 14px;
    height: 14px;
    flex: none;
    border: 2px solid var(--d2-border);
    border-top-color: var(--d2-accent);
    border-radius: 50%;
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (max-width: 767.98px) {
    /* subtitle in its own row below name and actions */
    .sub {
      order: 1;
      flex-basis: 100%;
      white-space: normal;
    }
  }
</style>
