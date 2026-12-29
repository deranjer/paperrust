// Running, waiting and recently finished background jobs for the top bar. The server has no push channel for jobs
// (the websocket only reports documents being consumed), so it is asked: often while something runs or the list is
// open, rarely otherwise, not at all while the page is hidden.
import { api } from '../../api/client'
import type { Paged } from '../../api/v1'
import { recentJobs, sortActive, type Job } from '../lib/jobs'

const BUSY_MS = 2000
const IDLE_MS = 10000

class JobsState {
  active = $state.raw<Job[]>([])
  recent = $state.raw<Job[]>([])
  /** Time of the last answer: durations are counted from here */
  now = $state(Date.now())
  loaded = $state(false)
  failed = $state(false)
  private answered = $state(false)
  /** For the pip on the button: busy as long as something runs or waits, unknown without a current answer */
  readonly status = $derived(!this.answered || this.failed ? 'unknown' : this.active.length ? 'running' : 'ok')
  private open = false
  private timer: ReturnType<typeof setTimeout> | undefined
  private running = false
  private again = false
  private started = false

  /** Start asking; returns the function that ends it */
  start() {
    this.started = true
    const visible = () => (document.hidden ? clearTimeout(this.timer) : this.poke())
    document.addEventListener('visibilitychange', visible)
    this.poke()
    return () => {
      this.started = false
      clearTimeout(this.timer)
      document.removeEventListener('visibilitychange', visible)
    }
  }

  setOpen(open: boolean) {
    this.open = open
    if (open) this.poke()
  }

  /** Ask now (something was just started, the list was opened) */
  poke() {
    if (!this.started) return
    if (this.running) this.again = true
    else void this.refresh()
  }

  private async refresh() {
    clearTimeout(this.timer)
    this.running = true
    try {
      const [active, done] = await Promise.all([
        api.get<Job[]>('/api/tasks/active/'),
        this.open ? api.get<Paged<Job>>('/api/tasks/?is_complete=true&page=1&page_size=50') : null,
      ])
      this.active = sortActive(active)
      if (done) {
        this.recent = recentJobs(done.results)
        this.loaded = true
      }
      this.failed = false
      this.answered = true
    } catch {
      this.failed = true
    }
    this.now = Date.now()
    this.running = false
    if (!this.started || document.hidden) return
    if (this.again) {
      this.again = false
      void this.refresh()
    } else this.timer = setTimeout(() => this.refresh(), !this.failed && (this.open || this.active.length) ? BUSY_MS : IDLE_MS)
  }
}

export const jobs = new JobsState()
