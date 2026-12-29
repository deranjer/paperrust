<!-- "File types" component: documents per file format as ranked bars (GET /api/statistics/). One hue, because the
     bars are named directly; PDF usually dominates, so every row also carries its number. -->
<script lang="ts">
  import { t, locale } from '../../lib/i18n'
  import { api } from '../../api/client'
  import { consumerStatus } from '../../stores/uploads.svelte'
  import type { Statistics } from '../../components/dashboard/widgets/statistics-widget/mime-names'
  import { fileTypeRows } from './filetypes'
  import Widget from './Widget.svelte'

  let s = $state<Statistics | null>(null)
  let failed = $state(false)
  const nf = $derived(new Intl.NumberFormat(locale()))
  const pf = $derived(new Intl.NumberFormat(locale(), { style: 'percent', maximumFractionDigits: 1 }))
  async function load() {
    try {
      s = await api.get<Statistics>('/api/statistics/')
      failed = false
    } catch {
      failed = true
    }
  }
  $effect(() => {
    load()
    return consumerStatus.onDocumentConsumptionFinished(() => load())
  })
  const rows = $derived(fileTypeRows(s?.document_file_type_counts, t('common.other')))
  const max = $derived(Math.max(1, ...rows.map((r) => r.count)))
</script>

<Widget id="filetypes" title={t('m.home.file_types')} icon="file-earmark">
  {#if failed}
    <p class="d2-muted" role="alert">{t('common.error')}</p>
  {:else if !s}
    <p class="d2-muted">{t('common.loading')}</p>
  {:else if rows.length === 0}
    <p class="d2-muted">{t('common.no_documents_found')}</p>
  {:else}
    <table aria-label={t('m.home.file_types_hint')}>
      <tbody>
        {#each rows as r (r.mime ?? '')}
          <tr title={`${r.name}: ${nf.format(r.count)} (${pf.format(r.share)})`}>
            <th scope="row">{r.label}</th>
            <td class="bar" aria-hidden="true"><span style:width={`${(r.count / max) * 100}%`}></span></td>
            <td class="n">{nf.format(r.count)}</td>
            <td class="n d2-muted">{pf.format(r.share)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</Widget>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--d2-fs-sm);
  }
  th,
  td {
    padding: 6px 0;
    font-weight: 500;
    text-align: left;
    white-space: nowrap;
  }
  th {
    max-width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bar {
    width: 100%;
    padding: 6px var(--d2-s3);
  }
  .bar span {
    display: block;
    min-width: 3px;
    height: 14px;
    border-radius: 0 4px 4px 0;
    background: var(--d2-info);
  }
  tr:hover .bar span {
    filter: brightness(1.12);
  }
  .n {
    padding-left: var(--d2-s2);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
</style>
