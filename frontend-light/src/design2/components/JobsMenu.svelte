<!-- Dropdown of the jobs button in the top bar: running and waiting background jobs, below the last finished ones.
     Loaded on first use (Header.svelte). Everything else (filter, details, dismiss) is on Manage → Tasks. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { locale, t } from '../../lib/i18n'
  import { router } from '../../router.svelte'
  import { consumerStatus, FileStatusPhase, FILE_STATUS_MESSAGES } from '../../stores/uploads.svelte'
  import { taskDisplayName, taskResultMessage, taskTypeLabel, triggerSourceLabel } from '../../components/admin/tasks/tasks'
  import { duration, isFailed, isRunning, type Job } from '../lib/jobs'
  import { SYMBOL } from '../lib/icons'
  import { jobs } from '../stores/jobs.svelte'
  import Icon from './Icon.svelte'
  import Menu from './Menu.svelte'

  let { onclose }: { onclose: () => void } = $props()
  onMount(() => {
    jobs.setOpen(true)
    return () => jobs.setOpen(false)
  })

  /** Progress of a document being consumed comes through the websocket */
  const upload = (j: Job) => consumerStatus.consumerStatus.find((s) => s.taskId && s.taskId === j.task_id && s.phase === FileStatusPhase.WORKING)
  const since = (iso: string | null | undefined) => (iso ? duration(jobs.now - Date.parse(iso), locale()) : '')
  function detail(j: Job): string {
    const name = taskDisplayName(j)
    const type = taskTypeLabel(j)
    return [name === type ? '' : type, triggerSourceLabel(j)].filter(Boolean).join(' · ')
  }
  const docOf = (j: Job) => (j.status === 'success' ? j.related_document_ids?.[0] : undefined)
</script>

{#snippet row(j: Job)}
  {@const up = upload(j)}
  {@const doc = docOf(j)}
  <li class="job" class:failed={isFailed(j)} data-status={j.status}>
    <span class="ico">
      {#if isRunning(j)}<span class="spin" aria-hidden="true"></span>{:else}<Icon name={isFailed(j) ? 'exclamation-triangle' : j.status === 'success' ? 'check-circle' : 'hourglass-split'} />{/if}
    </span>
    <div class="txt">
      {#if doc}<a class="name" href={router.href('documents/' + doc)} onclick={onclose}>{taskDisplayName(j)}</a>{:else}<span class="name">{taskDisplayName(j)}</span>{/if}
      <span class="sub">{detail(j)}</span>
      {#if up}
        <span class="sub">{FILE_STATUS_MESSAGES[up.message] ? t(FILE_STATUS_MESSAGES[up.message]) : up.message}</span>
        <span class="bar" role="progressbar" aria-label={taskDisplayName(j)} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(up.getProgress() * 100)}><span style:width="{Math.round(up.getProgress() * 100)}%"></span></span>
      {/if}
      {#if isFailed(j) && taskResultMessage(j)}<span class="sub err" title={taskResultMessage(j)}>{taskResultMessage(j)}</span>{/if}
    </div>
    <span class="when">
      {#if isRunning(j)}{since(j.date_started)}{:else if j.status === 'pending'}{t('m.jobs.waiting')}{:else}{t('m.jobs.ago', { PH: since(j.date_done ?? j.date_created) })}{/if}
    </span>
  </li>
{/snippet}

<Menu {onclose} label={t('m.jobs.title')} width="min(360px, calc(100vw - 16px))">
  <div id="d2-jobs-list">
    <div class="d2-menu-label">{t('admin.tasks.in_progress')}</div>
    {#if jobs.active.length}
      <ul>{#each jobs.active as j (j.id)}{@render row(j)}{/each}</ul>
    {:else}
      <p class="d2-muted none">{jobs.failed ? t('m.jobs.load_failed') : t('m.jobs.none')}</p>
    {/if}
    {#if jobs.recent.length}
      <div class="d2-menu-label">{t('admin.tasks.recently_completed')}</div>
      <ul>{#each jobs.recent as j (j.id)}{@render row(j)}{/each}</ul>
    {:else if !jobs.loaded && !jobs.failed}
      <p class="d2-muted none" aria-busy="true">{t('common.loading')}</p>
    {/if}
  </div>
  <div class="foot">
    <div class="d2-menu-sep"></div>
    <a class="d2-menu-item" href={router.href('tasks')} id="d2-jobs-all" onclick={onclose}><Icon name={SYMBOL.tasks} />{t('m.jobs.all')}</a>
  </div>
</Menu>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .job {
    display: flex;
    gap: var(--d2-s2);
    padding: var(--d2-s2);
    font-size: var(--d2-fs-sm);
  }
  .ico {
    flex: none;
    display: grid;
    place-items: center;
    width: 1rem;
    height: 1.25rem;
    color: var(--d2-text-3);
  }
  .failed .ico,
  .err {
    color: var(--d2-danger);
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    color: var(--d2-text);
    font-weight: 500;
  }
  .sub {
    color: var(--d2-text-2);
    font-size: var(--d2-fs-xs);
  }
  .sub.err {
    color: var(--d2-danger);
  }
  .when {
    flex: none;
    color: var(--d2-text-2);
    font-size: var(--d2-fs-xs);
    line-height: 1.25rem;
    font-variant-numeric: tabular-nums;
  }
  /* stays visible while a long list scrolls */
  .foot {
    position: sticky;
    bottom: 0;
    background: var(--d2-surface);
  }
  .none {
    padding: var(--d2-s2);
    font-size: var(--d2-fs-sm);
  }
  .bar {
    height: 4px;
    margin-top: 2px;
    border-radius: 2px;
    background: var(--d2-surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--d2-accent);
    transition: width 0.2s;
  }
  .spin {
    width: 14px;
    height: 14px;
    border: 2px solid var(--d2-border-strong);
    border-top-color: var(--d2-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
