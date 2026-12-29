// Background jobs of the top bar (docs/DESIGN2.md §4.1). Pure logic; polling: stores/jobs.svelte.ts.
import type { PaperlessTask } from '../../components/admin/tasks/tasks'

/** Task of `/api/tasks/` (API version 10) */
export interface Job extends PaperlessTask {
  date_started?: string | null
  date_done?: string | null
}

export const isRunning = (j: Job) => j.status === 'started'
export const isFailed = (j: Job) => j.status === 'failure' || j.status === 'revoked'

/** Running first (longest at the top), then the waiting ones in the order they were queued */
export function sortActive(list: Job[]): Job[] {
  const at = (j: Job) => Date.parse((isRunning(j) && j.date_started) || j.date_created || '') || 0
  return [...list].sort((a, b) => Number(isRunning(b)) - Number(isRunning(a)) || at(a) - at(b) || a.id - b.id)
}

/** The latest `n` finished jobs. Jobs of the timetable come every few minutes: only the latest of each kind, so they do not push the rest out */
export function recentJobs(list: Job[], n = 5): Job[] {
  const seen = new Set<string>()
  return list
    .filter((j) => {
      if (j.trigger_source !== 'scheduled') return true
      const key = `${j.task_type}:${isFailed(j)}`
      return !seen.has(key) && !!seen.add(key)
    })
    .slice(0, n)
}

/** Milliseconds as one rounded unit ("12 sec", "3 min", "2 hr") in the UI language */
export function duration(ms: number, locale: string): string {
  const s = Math.max(0, Math.round(ms / 1000))
  const [v, unit] = s < 60 ? [s, 'second'] : s < 3600 ? [Math.floor(s / 60), 'minute'] : s < 86400 ? [Math.floor(s / 3600), 'hour'] : [Math.floor(s / 86400), 'day']
  return new Intl.NumberFormat(locale, { style: 'unit', unit: unit as string, unitDisplay: 'short' }).format(v as number)
}
