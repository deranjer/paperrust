import { describe, expect, it } from 'vitest'
import { duration, recentJobs, sortActive, type Job } from './jobs'

const job = (id: number, o: Partial<Job> = {}): Job => ({ id, task_type: 'consume_file', task_type_display: '', trigger_source: 'web_ui', trigger_source_display: '', status: 'success', ...o })

it('sortActive: running before waiting, each oldest first', () => {
  const l = [
    job(4, { status: 'pending', date_created: '2026-01-01T10:04:00Z' }),
    job(3, { status: 'pending', date_created: '2026-01-01T10:03:00Z' }),
    job(2, { status: 'started', date_created: '2026-01-01T10:02:00Z', date_started: '2026-01-01T10:05:00Z' }),
    job(1, { status: 'started', date_created: '2026-01-01T10:01:00Z', date_started: '2026-01-01T10:04:30Z' }),
  ]
  expect(sortActive(l).map((j) => j.id)).toEqual([1, 2, 3, 4])
})

describe('recentJobs', () => {
  it('keeps only the latest scheduled job of a kind, but a failed one besides', () => {
    const s = (id: number, status = 'success') => job(id, { task_type: 'mail_fetch', trigger_source: 'scheduled', status })
    expect(recentJobs([s(9), s(8), s(7, 'failure'), job(6), job(5), s(4, 'failure')]).map((j) => j.id)).toEqual([9, 7, 6, 5])
  })
  it('limits the number', () => {
    expect(recentJobs([job(1), job(2), job(3)], 2).map((j) => j.id)).toEqual([1, 2])
  })
})

it('duration uses one unit and never goes negative', () => {
  expect(duration(-500, 'en-US')).toBe('0 sec')
  expect(duration(59_000, 'en-US')).toBe('59 sec')
  expect(duration(3_599_000, 'en-US')).toBe('59 min')
  expect(duration(7_300_000, 'en-US')).toBe('2 hr')
  expect(duration(200_000_000, 'en-US')).toBe('2 days')
})
