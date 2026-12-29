<!-- Bar on a home page component while customizing: grip, name, move and hide. -->
<script lang="ts">
  import { t } from '../../lib/i18n'
  import Icon from '../components/Icon.svelte'
  import { LABEL } from './labels'
  import type { WidgetId } from './widgets'

  let { id, first, last, onmove, onhide }: { id: WidgetId; first: boolean; last: boolean; onmove: (delta: number) => void; onhide: () => void } = $props()
  const name = $derived(t(LABEL[id][0]))
</script>

<div class="bar" title={t('m.home.drag_to_move')}>
  <span class="grip" aria-hidden="true">⋮⋮</span>
  <strong>{name}</strong>
  <button class="d2-btn ghost sm icon up" disabled={first} onclick={() => onmove(-1)} aria-label={`${t('m.settings.move_up')}: ${name}`} title={t('m.settings.move_up')}><Icon name="sort-up" /></button>
  <button class="d2-btn ghost sm icon down" disabled={last} onclick={() => onmove(1)} aria-label={`${t('m.settings.move_down')}: ${name}`} title={t('m.settings.move_down')}><Icon name="sort-down" /></button>
  <button class="d2-btn ghost sm icon hide" onclick={onhide} aria-label={t('m.home.hide_widget', { PH: name })} title={t('m.home.hide_widget', { PH: name })}><Icon name="x-lg" /></button>
</div>

<style>
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--d2-s1);
    padding: 2px var(--d2-s2);
    border-radius: var(--d2-r1);
    background: var(--d2-accent-soft);
    font-size: var(--d2-fs-sm);
    user-select: none;
  }
  .grip {
    width: 16px;
    color: var(--d2-text-2);
    letter-spacing: -3px;
    text-align: center;
  }
  strong {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
