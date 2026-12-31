//! Scan jobs: flow against the scanner and in-process management.
//!
//! Flow ([`run_scan`]):
//! 1. `ScannerStatus` (if present): not `Idle` → busy; on feed empty/jam → error.
//! 2. `POST ScanJobs` → job URL (`503` busy, `409` on feed = empty).
//! 3. `NextDocument` repeated: `200` = page, `503` = wait, `404` = done. Flatbed:
//!    done after the first page, then `DELETE` on the job (like sane-airscan). Other responses → read the status
//!    (jam / aborted by the device) → error.
//! 4. Cancel by the user: checked before every request → `DELETE` on the job.
//! 5. Limits ([`Limits`]): more than `max_pages` physical pages (a multi-page PDF in one answer
//!    counts with all its pages) or more than `max_job_bytes` in total → `DELETE` on the job and
//!    an error; a truncated batch is never imported. All running jobs of the process share one
//!    memory budget ([`MemoryBudget`], `max_total_bytes`): every received byte is charged
//!    [`MEMORY_FACTOR`] times (the page plus its copy while the PDF is built) until the PDF is
//!    written; a job that does not fit fails with `server_busy`, and no new job is admitted while
//!    the budget is nearly used up.
//!
//! Afterwards ([`execute`]): pages → PDF → hand-over to the pipeline (owner = user). The cancel
//! signal is checked again before the PDF is built and right before the hand-over; the hand-over
//! itself is the commit point (a cancel after it is refused, see [`ScanJob::cancel`]). A failed
//! hand-over is repeated with the same task id ([`HandoverPolicy`], `intake::hand_over`): the
//! finished PDF is only removed when the queue certainly does not have the task.
//!
//! Several scans, one document ([`JobSpec::hold`]): the job does not hand its pages over after the
//! scan but keeps them and waits ([`JobState::Waiting`]) – flatbed-only devices deliver one side at
//! a time. [`Registry::add_pages`] scans again with the same settings and appends, [`ScanJob::finish_pages`]
//! continues with the PDF. A failed or cancelled additional scan only costs its own pages; the job
//! waits again and shows the error. Each held page has its own id ([`HeldPage`]) and can be removed
//! ([`ScanJob::remove_page`]) or scanned again in its place ([`Registry::rescan_page`]); the old page
//! stays until the new one is there. The limits apply to all pages of the job together. Without any
//! action for the hold time the pages are handed over as they are, so that nothing scanned is lost.
//! A waiting job does not block its scanner for others.
//!
//! Jobs live only in memory of the process that started them (removed one hour after the end);
//! per scanner at most one runs (also only per process, see the contract "Known differences").

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::{Notify, watch};
use url::Url;
use uuid::Uuid;

use crate::escl::{Client, Next, Page, ScanError, ScanSettings, Source};
use crate::intake::{Handover, Intake, IntakeDoc};

/// Wait between `503` responses of `NextDocument`.
pub const RETRY_DELAY: Duration = Duration::from_millis(500);
/// At most this many `503` in a row (≈ 5 min at 500 ms).
pub const MAX_NOT_READY: u32 = 600;
/// At most this many pages per job (more = the job fails with `too_many_pages`).
pub const MAX_PAGES: usize = 500;
/// After a dropped connection the device is asked this many times what happened …
const DROP_CHECKS: u32 = 3;
/// … with this pause in between …
const DROP_CHECK_DELAY: Duration = Duration::from_secs(1);
/// … and this long per question.
const DROP_CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// Setting: total size of all pages of one job in MiB (they are held in memory until the PDF
/// is built).
pub const SETTING_MAX_JOB_MB: &str = "PAPERRUST_SCAN_MAX_JOB_MB";
/// Default for [`SETTING_MAX_JOB_MB`]: 1 GiB.
pub const DEFAULT_MAX_JOB_MB: u64 = 1024;
/// Allowed range for [`SETTING_MAX_JOB_MB`].
const MAX_JOB_MB_RANGE: std::ops::RangeInclusive<u64> = 1..=65536;
/// Setting: working memory in MiB that all scan jobs running at the same time may use together
/// (PR-341). Not set = [`MEMORY_FACTOR`] × [`SETTING_MAX_JOB_MB`], so that one job of the
/// largest allowed size always fits.
pub const SETTING_MAX_TOTAL_MB: &str = "PAPERRUST_SCAN_MAX_TOTAL_MB";
/// Allowed range for [`SETTING_MAX_TOTAL_MB`].
const MAX_TOTAL_MB_RANGE: std::ops::RangeInclusive<u64> = 1..=1_048_576;
/// Working memory charged per received byte until the PDF is written: the page itself plus its
/// copy in the PDF document while it is built (`pdf::jpegs_to_document` copies every image
/// stream; merged PDFs are parsed into a document model of similar size).
pub const MEMORY_FACTOR: u64 = 2;
/// A new job is only admitted while at least this much of the shared budget is free (room for
/// a typical page and its copy); less on installations with a smaller budget.
const ADMISSION_MIN_BYTES: u64 = 64 * 1024 * 1024;
/// How long a job waits for more pages before it is finished with the pages it has.
pub const HOLD_IDLE: Duration = Duration::from_secs(30 * 60);

/// Limits of one scan job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Physical pages per job; one page more fails the job.
    pub max_pages: usize,
    /// Sum of all page sizes per job in bytes.
    pub max_job_bytes: u64,
    /// Working memory of all jobs running at the same time in bytes ([`MemoryBudget`]).
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        let max_job_bytes = DEFAULT_MAX_JOB_MB * 1024 * 1024;
        Limits { max_pages: MAX_PAGES, max_job_bytes, max_total_bytes: max_job_bytes * MEMORY_FACTOR }
    }
}

impl Limits {
    /// Limits from a variable lookup (`pl_core::config::var` in production). Empty = default;
    /// an invalid value is an error (the caller decides how to report it).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Limits, String> {
        let mut l = Limits::default();
        if let Some(v) = get(SETTING_MAX_JOB_MB).filter(|v| !v.trim().is_empty()) {
            let mb = v
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|mb| MAX_JOB_MB_RANGE.contains(mb))
                .ok_or_else(|| format!("{SETTING_MAX_JOB_MB}: expected 1–65536 (MiB)"))?;
            l.max_job_bytes = mb * 1024 * 1024;
        }
        l.max_total_bytes = match get(SETTING_MAX_TOTAL_MB).filter(|v| !v.trim().is_empty()) {
            Some(v) => {
                let mb = v
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .filter(|mb| MAX_TOTAL_MB_RANGE.contains(mb))
                    .ok_or_else(|| format!("{SETTING_MAX_TOTAL_MB}: expected 1–1048576 (MiB)"))?;
                mb * 1024 * 1024
            }
            None => l.max_job_bytes.saturating_mul(MEMORY_FACTOR),
        };
        Ok(l)
    }

    /// Limits from the environment / saved settings; an invalid value is logged and the default
    /// is used (scanning stays possible, the limit stays conservative).
    pub fn from_env() -> Limits {
        Limits::from_lookup(pl_core::config::var).unwrap_or_else(|e| {
            tracing::warn!(target: "paperrust.scan", "invalid scan setting, using the default: {e}");
            Limits::default()
        })
    }
}

/// Working memory shared by all scan jobs of one [`Registry`] (PR-341). Jobs charge what they
/// hold ([`Reservation`]); nothing is ever evicted – a job that does not fit fails.
#[derive(Debug)]
pub struct MemoryBudget {
    max: AtomicU64,
    used: Mutex<u64>,
}

impl Default for MemoryBudget {
    /// Unlimited until [`MemoryBudget::set_max`] (the registry sets it at every job start).
    fn default() -> Self {
        MemoryBudget::new(u64::MAX)
    }
}

impl MemoryBudget {
    pub fn new(max_bytes: u64) -> Self {
        MemoryBudget { max: AtomicU64::new(max_bytes), used: Mutex::new(0) }
    }

    pub fn set_max(&self, max_bytes: u64) {
        self.max.store(max_bytes, Ordering::Relaxed);
    }

    pub fn max(&self) -> u64 {
        self.max.load(Ordering::Relaxed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, u64> {
        match self.used.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    /// Bytes charged by running jobs.
    pub fn used(&self) -> u64 {
        *self.lock()
    }

    pub fn available(&self) -> u64 {
        self.max().saturating_sub(self.used())
    }

    fn take(&self, bytes: u64) -> bool {
        let mut used = self.lock();
        match used.checked_add(bytes) {
            Some(n) if n <= self.max() => {
                *used = n;
                true
            }
            _ => false,
        }
    }

    fn give_back(&self, bytes: u64) {
        let mut used = self.lock();
        *used = used.saturating_sub(bytes);
    }

    /// Empty reservation of one job; grows with every page, released when dropped.
    pub fn reserve(self: &Arc<Self>) -> Reservation {
        Reservation { budget: self.clone(), bytes: 0 }
    }
}

/// What one job has charged to the [`MemoryBudget`]; given back when dropped.
#[derive(Debug)]
pub struct Reservation {
    budget: Arc<MemoryBudget>,
    bytes: u64,
}

impl Reservation {
    /// Charge `bytes` more; `false` (nothing charged) if the shared budget does not have them.
    pub fn grow(&mut self, bytes: u64) -> bool {
        if !self.budget.take(bytes) {
            return false;
        }
        self.bytes = self.bytes.saturating_add(bytes);
        true
    }

    /// Bytes charged by this job.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn budget(&self) -> &MemoryBudget {
        &self.budget
    }

    /// Give `bytes` of the charge back.
    fn shrink(&mut self, bytes: u64) {
        let bytes = bytes.min(self.bytes);
        self.bytes -= bytes;
        self.budget.give_back(bytes);
    }

    /// Take over what `other` has charged (same budget).
    fn absorb(&mut self, mut other: Reservation) {
        self.bytes = self.bytes.saturating_add(std::mem::take(&mut other.bytes));
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.budget.give_back(self.bytes);
    }
}

/// How often and how patiently a finished scan is handed to the pipeline (PR-414).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandoverPolicy {
    /// Attempts in total (at least one).
    pub attempts: u32,
    /// Wait before the second attempt; doubled before each further one.
    pub delay: Duration,
}

impl Default for HandoverPolicy {
    /// 5 attempts, waits of 2, 4, 8 and 16 s: about half a minute for a short queue/database
    /// outage, while the scan job stays in `processing`.
    fn default() -> Self {
        HandoverPolicy { attempts: 5, delay: Duration::from_secs(2) }
    }
}

/// Progress while scanning.
pub trait Progress: Send + Sync {
    fn page(&self, n: usize);
}

impl<F: Fn(usize) + Send + Sync> Progress for F {
    fn page(&self, n: usize) {
        self(n)
    }
}

async fn status_error(client: &Client, job: &Url, code: u16) -> ScanError {
    match client.status().await {
        Ok(s) if s.adf_jam() => ScanError::Jam,
        Ok(s) => match s.job(job.as_str()) {
            Some((_, _, reasons)) if reasons.iter().any(|r| r.contains("Jam")) => ScanError::Jam,
            Some((_, state, _)) if state == "Canceled" || state == "Aborted" => ScanError::Cancelled,
            _ => ScanError::Protocol(format!("next page: HTTP {code}")),
        },
        Err(_) => ScanError::Protocol(format!("next page: HTTP {code}")),
    }
}

/// The device was reachable a moment ago and then dropped the connection. Some devices do that on
/// a paper jam instead of answering with an error (seen with an Epson ET-3850, whose status then
/// says `Processing` + `ScannerAdfJam`), so ask for the status. A few times, because the jam may
/// show up there a little later. Only a device that does not answer at all is `unreachable`.
async fn dropped(client: &Client, e: ScanError) -> ScanError {
    if !matches!(e, ScanError::Unreachable(_)) {
        return e;
    }
    let mut answered = false;
    for n in 0..DROP_CHECKS {
        if n > 0 {
            tokio::time::sleep(DROP_CHECK_DELAY).await;
        }
        match tokio::time::timeout(DROP_CHECK_TIMEOUT, client.status()).await {
            Ok(Ok(s)) if s.adf_jam() => return ScanError::Jam,
            Err(_) | Ok(Err(ScanError::Unreachable(_))) => {}
            Ok(_) => answered = true,
        }
    }
    if answered { ScanError::Protocol(format!("connection lost during the scan ({e})")) } else { e }
}

/// Fetch the pages of a job from the scanner (without a shared memory budget; the per-job
/// limits apply). Jobs of the [`Registry`] use [`run_scan_budgeted`].
pub async fn run_scan(
    client: &Client,
    settings: &ScanSettings,
    limits: &Limits,
    cancel: &watch::Receiver<bool>,
    progress: &dyn Progress,
) -> Result<Vec<Page>, ScanError> {
    let mut memory = Arc::new(MemoryBudget::default()).reserve();
    run_scan_budgeted(client, settings, limits, cancel, progress, &mut memory).await
}

/// Physical pages of one answer; a PDF is parsed off the async threads. `None` = the count
/// could not be determined (the counting task died).
async fn count_pages(p: Page) -> Option<(Page, usize)> {
    if !p.data.starts_with(b"%PDF") {
        return Some((p, 1));
    }
    tokio::task::spawn_blocking(move || {
        let n = crate::pdf::physical_pages(&p);
        (p, n)
    })
    .await
    .ok()
}

/// Fetch the pages of a job from the scanner. Every page is charged to `memory`
/// ([`MEMORY_FACTOR`] × its size); the caller keeps the reservation until the PDF is written.
/// `progress` reports physical pages.
pub async fn run_scan_budgeted(
    client: &Client,
    settings: &ScanSettings,
    limits: &Limits,
    cancel: &watch::Receiver<bool>,
    progress: &dyn Progress,
    memory: &mut Reservation,
) -> Result<Vec<Page>, ScanError> {
    let cancelled = || *cancel.borrow();
    // 1. Status beforehand (devices without ScannerStatus: continue)
    if let Ok(s) = client.status().await {
        // Jam before busy: a jammed device may stay in `Processing` until the paper is removed,
        // and then does not scan from the glass either.
        if s.adf_jam() && (settings.source.is_feeder() || !s.is_idle()) {
            return Err(ScanError::Jam);
        }
        if !s.is_idle() {
            return Err(ScanError::Busy);
        }
        if settings.source.is_feeder() && s.adf_empty() {
            return Err(ScanError::AdfEmpty);
        }
    }
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    // 2. Job
    let job = match client.create_job(settings).await {
        Ok(job) => job,
        Err(e) => return Err(dropped(client, e).await),
    };
    let mut pages: Vec<Page> = Vec::new();
    let mut page_count: usize = 0;
    let mut total_bytes: u64 = 0;
    let mut not_ready = 0u32;
    // 3. Pages
    loop {
        if cancelled() {
            client.cancel(&job).await;
            return Err(ScanError::Cancelled);
        }
        // Never read more than the rest of the job budget or of the shared memory budget
        // (+1 byte to detect the overflow).
        let job_cap = limits.max_job_bytes.saturating_sub(total_bytes).saturating_add(1);
        let mem_cap = (memory.budget().available() / MEMORY_FACTOR).saturating_add(1);
        let page_limit = usize::try_from(job_cap.min(mem_cap)).unwrap_or(usize::MAX).min(crate::escl::MAX_PAGE_BYTES);
        match client.next_document_limited(&job, page_limit).await {
            Ok(Next::Page(p)) => {
                not_ready = 0;
                let bytes = p.data.len() as u64;
                // PR-340: count physical pages – one answer may be a whole multi-page PDF.
                let Some((p, n)) = count_pages(p).await else {
                    client.cancel(&job).await;
                    return Err(ScanError::Pdf("could not count the pages of a scanned PDF".into()));
                };
                // More pages than allowed (the device still has paper, or one PDF is too
                // long) → fail instead of importing a truncated batch.
                if page_count.saturating_add(n) > limits.max_pages {
                    client.cancel(&job).await;
                    return Err(ScanError::TooManyPages(limits.max_pages));
                }
                page_count += n;
                total_bytes = total_bytes.saturating_add(bytes);
                if total_bytes > limits.max_job_bytes {
                    client.cancel(&job).await;
                    return Err(ScanError::JobTooLarge(limits.max_job_bytes));
                }
                // PR-341: another job may have used the shared budget up meanwhile.
                if !memory.grow(bytes.saturating_mul(MEMORY_FACTOR)) {
                    client.cancel(&job).await;
                    return Err(ScanError::MemoryBudget(memory.budget().max()));
                }
                pages.push(p);
                progress.page(page_count);
                if settings.source == Source::Flatbed {
                    // Close the job on the device (like sane-airscan): some keep it open until the
                    // end of the pages was asked for and answer the next scan with "busy".
                    client.cancel(&job).await;
                    break;
                }
            }
            // The page did not fit into the rest of the job budget or of the shared memory
            // budget (a single page above MAX_PAGE_BYTES stays `too_large`).
            Err(ScanError::TooLarge) if page_limit < crate::escl::MAX_PAGE_BYTES => {
                client.cancel(&job).await;
                return Err(if mem_cap < job_cap {
                    ScanError::MemoryBudget(memory.budget().max())
                } else {
                    ScanError::JobTooLarge(limits.max_job_bytes)
                });
            }
            Ok(Next::NotReady) => {
                not_ready += 1;
                if not_ready > MAX_NOT_READY {
                    client.cancel(&job).await;
                    return Err(ScanError::Protocol("scanner did not deliver a page in time".into()));
                }
                tokio::time::sleep(RETRY_DELAY).await;
            }
            Ok(Next::Done) => {
                if pages.is_empty() {
                    // Not a single page: read the cause from the status
                    return Err(match client.status().await {
                        Ok(s) if s.adf_jam() => ScanError::Jam,
                        Ok(s) if settings.source.is_feeder() && s.adf_empty() => ScanError::AdfEmpty,
                        _ => ScanError::Protocol("scanner delivered no page".into()),
                    });
                }
                // a jam after a few pages is reported by the device as job abort / AdfJam
                if let Ok(s) = client.status().await {
                    if s.adf_jam() {
                        return Err(ScanError::Jam);
                    }
                    if let Some((_, state, reasons)) = s.job(job.as_str())
                        && state == "Aborted"
                        && reasons.iter().any(|r| r.contains("Jam"))
                    {
                        return Err(ScanError::Jam);
                    }
                }
                break;
            }
            Ok(Next::Failed(code)) => {
                let e = status_error(client, &job, code).await;
                client.cancel(&job).await;
                return Err(e);
            }
            Err(e) => {
                let e = dropped(client, e).await;
                client.cancel(&job).await;
                return Err(if cancelled() { ScanError::Cancelled } else { e });
            }
        }
    }
    Ok(pages)
}

// ------------------------------------------------------------------------------ Management

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Scanning,
    /// Pages are held; waiting for more pages, finish or cancel ([`JobSpec::hold`]).
    Waiting,
    Processing,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobError {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewState {
    /// Not made yet.
    Pending,
    Ready,
    /// The page cannot be shown (the device delivered a PDF, no memory).
    None,
}

/// A page kept by a job that holds its pages, in the order of the document.
#[derive(Debug, Clone, Serialize)]
pub struct HeldPage {
    /// Stays the same when other pages are removed; a page scanned again gets a new one.
    pub id: u32,
    pub preview: PreviewState,
    /// Can be removed or scanned again. `false` for the pages of a multi-page PDF from the device.
    pub single: bool,
}

/// Public state of a job (response of `GET /api/x-scan/jobs/{id}/`).
#[derive(Debug, Clone, Serialize)]
pub struct JobView {
    pub id: Uuid,
    pub scanner: i64,
    pub source: &'static str,
    pub state: JobState,
    pub pages: usize,
    /// The pages kept so far (without those of a running scan); empty once they are not collected
    /// any more.
    pub held: Vec<HeldPage>,
    /// Id of the held page that is being scanned again.
    pub rescanning: Option<u32>,
    /// The job collects several scans into one document ([`JobSpec::hold`]).
    pub hold: bool,
    /// Why the job failed; in `waiting`: why the last additional scan brought no pages.
    pub error: Option<JobError>,
    /// Task of the pipeline (`/api/tasks/?task_id=…`)
    pub task_id: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
}

pub struct ScanJob {
    pub user_id: i64,
    view: Mutex<JobView>,
    cancel: watch::Sender<bool>,
    /// Set (under the `view` lock) right before the hand-over to the pipeline; from then on a
    /// cancel is refused, because the document may already be queued.
    committed: AtomicBool,
    finished: Mutex<Option<Instant>>,
    /// Wakes the waiting task after a state change; the state itself says what to do.
    wake: Notify,
    /// Small pictures of the held pages; `None` once the pages are no longer collected.
    previews: Mutex<Option<Previews>>,
}

/// Small pictures of the held pages by page id.
struct Previews {
    pages: HashMap<u32, Arc<Vec<u8>>>,
    memory: Reservation,
}

impl Previews {
    fn remove(&mut self, id: u32) {
        if let Some(p) = self.pages.remove(&id) {
            self.memory.shrink(p.len() as u64);
        }
    }
}

/// One answer of the device, kept for the document.
struct Kept {
    /// Id of its (first) page.
    id: u32,
    /// Physical pages in it.
    count: usize,
    /// Which side of the sheet (1 = back; only with the double-sided feeder).
    side: usize,
    page: Page,
}

impl Kept {
    fn held(&self) -> impl Iterator<Item = HeldPage> + '_ {
        (0..self.count).map(|n| HeldPage { id: self.id + n as u32, preview: PreviewState::Pending, single: self.count == 1 })
    }
}

/// What a waiting job does next.
enum Step {
    Scan,
    Finish,
    Discard,
}

/// Outcome of one scan of a job that holds its pages.
enum Settled {
    /// The new pages belong to the job, it waits.
    Kept(Vec<Kept>),
    /// The new pages do not count, the job waits with the pages it had before.
    Dropped,
    /// There are no earlier pages: the job is over.
    Over(ScanError),
}

fn job_error(e: &ScanError) -> JobError {
    JobError { code: e.code(), message: e.to_string() }
}

/// Place of a held page that can be removed or scanned again.
fn single_page(v: &JobView, id: u32) -> Result<usize, ScanError> {
    v.held.iter().position(|h| h.id == id && h.single).ok_or(ScanError::PageUnknown)
}

impl ScanJob {
    fn lock_view(&self) -> std::sync::MutexGuard<'_, JobView> {
        match self.view.lock() {
            Ok(v) => v,
            Err(p) => p.into_inner(),
        }
    }

    pub fn view(&self) -> JobView {
        match self.view.lock() {
            Ok(v) => v.clone(),
            Err(p) => p.into_inner().clone(),
        }
    }

    fn update(&self, f: impl FnOnce(&mut JobView)) {
        match self.view.lock() {
            Ok(mut v) => f(&mut v),
            Err(p) => f(&mut p.into_inner()),
        }
    }

    fn finish(&self, state: JobState, error: Option<ScanError>) {
        self.update(|v| {
            v.state = state;
            v.error = error.as_ref().map(job_error);
        });
        self.mark_finished();
    }

    fn mark_finished(&self) {
        if let Ok(mut f) = self.finished.lock() {
            *f = Some(Instant::now());
        }
    }

    /// Scanning or building the document. A waiting job is not running: the scanner is free.
    pub fn is_running(&self) -> bool {
        matches!(self.view().state, JobState::Scanning | JobState::Processing)
    }

    /// Not over yet (running or waiting for more pages).
    pub fn is_open(&self) -> bool {
        self.is_running() || self.view().state == JobState::Waiting
    }

    /// Request cancellation. A waiting job is discarded with all its pages; while additional pages
    /// are being scanned only that scan is cancelled and the earlier pages stay. `false` if the job
    /// has already ended or is being handed over to the pipeline (then the document will be
    /// imported). Decided under the `view` lock, like [`ScanJob::commit`], so a confirmed cancel
    /// never ends with an imported document.
    pub fn cancel(&self) -> bool {
        let mut guard = self.lock_view();
        if guard.state == JobState::Waiting {
            guard.state = JobState::Cancelled;
            guard.error = Some(job_error(&ScanError::Cancelled));
            self.mark_finished();
            self.wake.notify_one();
            return true;
        }
        if !matches!(guard.state, JobState::Scanning | JobState::Processing) || self.committed.load(Ordering::SeqCst) {
            return false;
        }
        let _ = self.cancel.send(true);
        true
    }

    /// No more pages: build the document from the held ones.
    pub fn finish_pages(&self) -> Result<(), ScanError> {
        self.leave_waiting(JobState::Processing, None)
    }

    /// Take a held page out. Without its last page the job is over, like after [`ScanJob::cancel`].
    pub fn remove_page(&self, id: u32) -> Result<(), ScanError> {
        let mut v = self.lock_view();
        if v.state != JobState::Waiting {
            return Err(ScanError::NotWaiting);
        }
        let i = single_page(&v, id)?;
        v.held.remove(i);
        v.pages = v.held.len();
        v.error = None;
        if let Some(p) = self.lock_previews().as_mut() {
            p.remove(id);
        }
        if v.held.is_empty() {
            v.state = JobState::Cancelled;
            v.error = Some(job_error(&ScanError::Cancelled));
            self.mark_finished();
        }
        // the task starts the hold time anew or ends
        self.wake.notify_one();
        Ok(())
    }

    /// `Waiting` → `next`, decided under the `view` lock (two requests cannot both win).
    fn leave_waiting(&self, next: JobState, rescan: Option<u32>) -> Result<(), ScanError> {
        let mut v = self.lock_view();
        if v.state != JobState::Waiting {
            return Err(ScanError::NotWaiting);
        }
        if let Some(id) = rescan {
            single_page(&v, id)?;
        }
        v.state = next;
        v.rescanning = rescan;
        v.error = None;
        self.wake.notify_one();
        Ok(())
    }

    /// End of one scan of a job that holds its pages: `result` are its pages, which are appended or
    /// take the place of the one scanned again. Decided under the `view` lock like
    /// [`ScanJob::cancel`]: a confirmed cancel never keeps the new pages.
    fn settle(&self, result: Result<Vec<Kept>, ScanError>) -> Settled {
        let mut v = self.lock_view();
        let result = if self.cancel_requested() { result.and(Err(ScanError::Cancelled)) } else { result };
        // the cancel (if any) belonged to this scan only
        self.cancel.send_replace(false);
        let settled = match result {
            Err(e) if v.held.is_empty() => return Settled::Over(e),
            Err(e) => {
                v.error = Some(job_error(&e));
                Settled::Dropped
            }
            Ok(new) => {
                let held: Vec<HeldPage> = new.iter().flat_map(Kept::held).collect();
                match v.rescanning.and_then(|id| v.held.iter().position(|h| h.id == id)) {
                    Some(i) => {
                        let old = v.held.splice(i..=i, held).next();
                        if let (Some(old), Some(p)) = (old, self.lock_previews().as_mut()) {
                            p.remove(old.id);
                        }
                    }
                    None => v.held.extend(held),
                }
                Settled::Kept(new)
            }
        };
        v.rescanning = None;
        v.pages = v.held.len();
        v.state = JobState::Waiting;
        settled
    }

    /// Wait until the job leaves `Waiting`; after `idle` it is finished with the pages it has.
    async fn next_step(&self, idle: Duration) -> Step {
        let deadline = tokio::time::sleep(idle);
        tokio::pin!(deadline);
        loop {
            match self.view().state {
                JobState::Waiting => {}
                JobState::Scanning => return Step::Scan,
                JobState::Processing => return Step::Finish,
                JobState::Done | JobState::Failed | JobState::Cancelled => return Step::Discard,
            }
            tokio::select! {
                // still waiting = a page was removed: somebody is at it, start the time anew
                () = self.wake.notified() => deadline.as_mut().reset(tokio::time::Instant::now() + idle),
                () = &mut deadline => {
                    // an error only means that somebody else was faster; the state is read again
                    let _ = self.finish_pages();
                }
            }
        }
    }

    fn lock_previews(&self) -> std::sync::MutexGuard<'_, Option<Previews>> {
        match self.previews.lock() {
            Ok(p) => p,
            Err(p) => p.into_inner(),
        }
    }

    /// Small JPEG of the held page with this id. `None`: no such page, not ready yet, cannot be
    /// shown, or the pages are no longer collected.
    pub fn preview(&self, id: u32) -> Option<Arc<Vec<u8>>> {
        self.lock_previews().as_ref()?.pages.get(&id).cloned()
    }

    /// Does this page still wait for its picture?
    fn wants_preview(&self, id: u32) -> bool {
        self.lock_view().held.iter().any(|h| h.id == id && h.preview == PreviewState::Pending)
    }

    /// The picture of a kept answer; without effect if the page was removed meanwhile.
    fn add_preview(&self, id: u32, count: usize, picture: Option<Vec<u8>>) {
        let mut v = self.lock_view();
        let mut previews = self.lock_previews();
        let Some(p) = previews.as_mut() else { return };
        for h in v.held.iter_mut().filter(|h| (id..id + count as u32).contains(&h.id)) {
            h.preview = match &picture {
                Some(b) if count == 1 && p.memory.grow(b.len() as u64) => {
                    p.pages.insert(id, Arc::new(b.clone()));
                    PreviewState::Ready
                }
                _ => PreviewState::None,
            };
        }
    }

    fn cancel_requested(&self) -> bool {
        *self.cancel.borrow()
    }

    /// Commit point before the hand-over: `false` if a cancel came first, otherwise later
    /// cancels are refused.
    fn commit(&self) -> bool {
        let _guard = match self.view.lock() {
            Ok(v) => v,
            Err(p) => p.into_inner(),
        };
        if self.cancel_requested() {
            return false;
        }
        self.committed.store(true, Ordering::SeqCst);
        true
    }
}

/// Everything for a job.
pub struct JobSpec {
    pub scanner_id: i64,
    pub client: Client,
    pub settings: ScanSettings,
    pub user_id: i64,
    pub title: Option<String>,
    pub scratch: PathBuf,
    pub intake: Arc<dyn Intake>,
    /// Page and size limits ([`Limits::from_env`] in production).
    pub limits: Limits,
    /// Retries of the hand-over to the pipeline ([`HandoverPolicy::default`] in production).
    pub handover: HandoverPolicy,
    /// `Some(idle)`: keep the pages after the scan and wait for more pages or
    /// [`ScanJob::finish_pages`], at most `idle` ([`HOLD_IDLE`] in production) after each scan.
    /// `None`: hand the document over right after the scan.
    pub hold: Option<Duration>,
}

#[derive(Default)]
pub struct Registry {
    jobs: Mutex<HashMap<Uuid, Arc<ScanJob>>>,
    /// Working memory shared by the jobs of this registry (PR-341).
    budget: Arc<MemoryBudget>,
}

/// Process-wide management.
pub fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(Registry::default)
}

const KEEP_FINISHED: Duration = Duration::from_secs(3600);

impl Registry {
    pub fn get(&self, id: Uuid) -> Option<Arc<ScanJob>> {
        self.jobs.lock().ok()?.get(&id).cloned()
    }

    /// Jobs of a user that are not over yet, oldest first (to pick them up again after the page
    /// was closed).
    pub fn open_jobs(&self, user_id: i64) -> Vec<JobView> {
        let Ok(map) = self.jobs.lock() else { return Vec::new() };
        let mut v: Vec<JobView> = map.values().filter(|j| j.user_id == user_id && j.is_open()).map(|j| j.view()).collect();
        v.sort_by_key(|j| j.created);
        v
    }

    /// Scan again with the settings of a waiting job and append the pages. `Err(Busy)` if another
    /// job is using the scanner, `Err(NotWaiting)` if the job is not waiting.
    pub fn add_pages(&self, job: &ScanJob) -> Result<(), ScanError> {
        self.scan_more(job, None)
    }

    /// Scan one held page again; the new page takes its place. Until then, and if the scan fails, the
    /// old one stays. With the feeder exactly one sheet is expected (`one_sheet`), of a double-sided
    /// scan the same side is taken. Errors as [`Registry::add_pages`], `Err(PageUnknown)` if there is
    /// no such page.
    pub fn rescan_page(&self, job: &ScanJob, id: u32) -> Result<(), ScanError> {
        self.scan_more(job, Some(id))
    }

    fn scan_more(&self, job: &ScanJob, rescan: Option<u32>) -> Result<(), ScanError> {
        let map = self.jobs.lock().map_err(|_| ScanError::Protocol("job registry poisoned".into()))?;
        let view = job.view();
        if view.state != JobState::Waiting {
            return Err(ScanError::NotWaiting);
        }
        if map.values().any(|j| j.view().scanner == view.scanner && j.is_running()) {
            return Err(ScanError::Busy);
        }
        // under the registry lock, so that no other job can take the scanner in between
        job.leave_waiting(JobState::Scanning, rescan)
    }

    /// The shared memory budget (diagnostics, tests).
    pub fn budget(&self) -> &Arc<MemoryBudget> {
        &self.budget
    }

    fn prune(map: &mut HashMap<Uuid, Arc<ScanJob>>) {
        map.retain(|_, j| match j.finished.lock().ok().and_then(|f| *f) {
            Some(t) => t.elapsed() < KEEP_FINISHED,
            None => true,
        });
    }

    /// Start a job. `Err(Busy)` if one is already running on this scanner, `Err(MemoryBudget)`
    /// if the jobs already running leave (nearly) nothing of the shared memory budget.
    pub fn start(&self, spec: JobSpec) -> Result<Arc<ScanJob>, ScanError> {
        let (tx, rx) = watch::channel(false);
        let id = Uuid::new_v4();
        let job = Arc::new(ScanJob {
            user_id: spec.user_id,
            view: Mutex::new(JobView {
                id,
                scanner: spec.scanner_id,
                source: spec.settings.source.as_str(),
                state: JobState::Scanning,
                pages: 0,
                held: Vec::new(),
                rescanning: None,
                hold: spec.hold.is_some(),
                error: None,
                task_id: None,
                created: chrono::Utc::now(),
            }),
            cancel: tx,
            committed: AtomicBool::new(false),
            finished: Mutex::new(None),
            wake: Notify::new(),
            previews: Mutex::new(spec.hold.map(|_| Previews { pages: HashMap::new(), memory: self.budget.reserve() })),
        });
        {
            let mut map = self.jobs.lock().map_err(|_| ScanError::Protocol("job registry poisoned".into()))?;
            Self::prune(&mut map);
            if map.values().any(|j| j.view().scanner == spec.scanner_id && j.is_running()) {
                return Err(ScanError::Busy);
            }
            // PR-341: admission against the memory the running jobs already hold
            let max = spec.limits.max_total_bytes;
            self.budget.set_max(max);
            if self.budget.available() < ADMISSION_MIN_BYTES.min(max) {
                return Err(ScanError::MemoryBudget(max));
            }
            map.insert(id, job.clone());
        }
        let j = job.clone();
        let memory = self.budget.reserve();
        tokio::spawn(async move { execute(j, spec, rx, memory).await });
        Ok(job)
    }
}

/// Errors of an additional scan name the limits of the whole job, not what was left of them.
fn whole_job_limit(e: ScanError, limits: &Limits) -> ScanError {
    match e {
        ScanError::TooManyPages(_) => ScanError::TooManyPages(limits.max_pages),
        ScanError::JobTooLarge(_) => ScanError::JobTooLarge(limits.max_job_bytes),
        e => e,
    }
}

/// Small pictures of the held `pages` that have none yet, one after the other. Stops at any point
/// without harm, the page in progress is done again the next time. Decoding is charged to the shared
/// budget for its duration; a page that does not fit gets no picture.
async fn make_previews(job: &ScanJob, pages: &[Kept], budget: &Arc<MemoryBudget>) {
    for k in pages {
        if !job.wants_preview(k.id) {
            continue;
        }
        let mut work = budget.reserve();
        let fits = crate::pdf::preview_cost(&k.page).is_some_and(|c| work.grow(c.saturating_add(k.page.data.len() as u64)));
        let picture = if fits {
            let data = k.page.data.clone();
            tokio::task::spawn_blocking(move || {
                // in here, so that it is held until the decoder is done even if nobody waits for it
                let _work = work;
                crate::pdf::preview(&data)
            })
            .await
            .unwrap_or(None)
        } else {
            None
        };
        job.add_preview(k.id, k.count, picture);
    }
}

/// Give the scanned pages their ids. For a page scanned again (`old`) only the same side of the one
/// sheet counts.
async fn keep(new: Vec<Page>, old: Option<&Kept>, duplex: bool, next_id: &mut u32) -> Result<Vec<Kept>, ScanError> {
    let mut kept = Vec::with_capacity(new.len());
    for (n, page) in new.into_iter().enumerate() {
        let side = if duplex { n % 2 } else { 0 };
        if old.is_some_and(|o| o.side != side) {
            continue;
        }
        let (page, count) = count_pages(page).await.ok_or_else(|| ScanError::Pdf("could not count the pages of a scanned PDF".into()))?;
        kept.push(Kept { id: *next_id, count, side, page });
        *next_id += count as u32;
    }
    match old {
        Some(_) if kept.is_empty() => Err(ScanError::Protocol("scanner did not deliver this side of the sheet".into())),
        Some(_) if kept.iter().map(|k| k.count).sum::<usize>() != 1 => Err(ScanError::OneSheet),
        _ => Ok(kept),
    }
}

/// All scans of a job until its pages are complete. `None` = the job is over (state set).
async fn collect_pages(job: &Arc<ScanJob>, spec: &JobSpec, rx: &watch::Receiver<bool>, memory: &mut Reservation) -> Option<Vec<Page>> {
    let mut pages: Vec<Kept> = Vec::new();
    let mut next_id = 1u32;
    let duplex = spec.settings.source == Source::AdfDuplex;
    loop {
        let view = job.view();
        let count = view.held.len();
        // place in `pages` of the page to scan again
        let replace = view.rescanning.and_then(|id| pages.iter().position(|k| k.id == id));
        let bytes: u64 = pages.iter().enumerate().filter(|(i, _)| Some(*i) != replace).map(|(_, k)| k.page.data.len() as u64).sum();
        let limits = Limits {
            max_pages: match replace {
                // one sheet: more would not belong to this page
                Some(_) => 1 + usize::from(duplex),
                None => spec.limits.max_pages.saturating_sub(count),
            },
            max_job_bytes: spec.limits.max_job_bytes.saturating_sub(bytes),
            ..spec.limits
        };
        // own reservation per scan: given back if its pages do not count
        let mut extra = memory.budget.reserve();
        let j2 = job.clone();
        let progress = move |n: usize| {
            if replace.is_none() {
                j2.update(|v| v.pages = count + n);
            }
        };
        let result = run_scan_budgeted(&spec.client, &spec.settings, &limits, rx, &progress, &mut extra).await;
        let result = result.map_err(|e| match e {
            ScanError::TooManyPages(_) if replace.is_some() => ScanError::OneSheet,
            e => whole_job_limit(e, &spec.limits),
        });
        if let Err(e) = &result
            && !matches!(e, ScanError::Cancelled)
        {
            tracing::info!(target: "paperrust.scan", scanner = spec.scanner_id, code = e.code(), held = count, "scan failed: {e}");
        }
        let Some(idle) = spec.hold else {
            return match result {
                Ok(new) => {
                    memory.absorb(extra);
                    job.update(|v| v.state = JobState::Processing);
                    Some(new)
                }
                Err(e) => {
                    job.finish(if matches!(e, ScanError::Cancelled) { JobState::Cancelled } else { JobState::Failed }, Some(e));
                    None
                }
            };
        };
        let result = match result {
            Ok(new) => keep(new, replace.map(|i| &pages[i]), duplex, &mut next_id).await,
            Err(e) => Err(e),
        };
        match job.settle(result) {
            Settled::Kept(new) => {
                // charge what is kept (of a sheet scanned again on both sides only one)
                let kept: u64 = new.iter().map(|k| charge(&k.page)).sum();
                extra.shrink(extra.bytes().saturating_sub(kept));
                memory.absorb(extra);
                match replace {
                    Some(i) => {
                        for old in pages.splice(i..=i, new) {
                            memory.shrink(charge(&old.page));
                        }
                    }
                    None => pages.extend(new),
                }
            }
            Settled::Dropped => drop(extra),
            Settled::Over(e) => {
                job.finish(if matches!(e, ScanError::Cancelled) { JobState::Cancelled } else { JobState::Failed }, Some(e));
                return None;
            }
        }
        let step = {
            let next = job.next_step(idle);
            let previews = make_previews(job, &pages, &memory.budget);
            tokio::pin!(next, previews);
            tokio::select! {
                biased;
                step = &mut next => step,
                () = &mut previews => next.await,
            }
        };
        // removed while waiting; no page can be removed any more until the next wait
        let held = job.view().held;
        pages.retain(|k| {
            let keep = held.iter().any(|h| h.id == k.id);
            if !keep {
                memory.shrink(charge(&k.page));
            }
            keep
        });
        match step {
            Step::Scan => {}
            Step::Finish => return Some(pages.into_iter().map(|k| k.page).collect()),
            Step::Discard => return None,
        }
    }
}

/// What a kept page is charged to the shared budget.
fn charge(p: &Page) -> u64 {
    (p.data.len() as u64).saturating_mul(MEMORY_FACTOR)
}

async fn execute(job: Arc<ScanJob>, spec: JobSpec, rx: watch::Receiver<bool>, mut memory: Reservation) {
    let pages = collect_pages(&job, &spec, &rx, &mut memory).await;
    // nothing to review any more: give the memory of the small pictures back
    *job.lock_previews() = None;
    job.update(|v| v.held = Vec::new());
    let Some(pages) = pages else { return };
    // A cancel can arrive while the last NextDocument request is running (the scan loop checks
    // only before each request).
    if job.cancel_requested() {
        return job.finish(JobState::Cancelled, Some(ScanError::Cancelled));
    }
    let name = format!("scan-{}.pdf", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"));
    let dir = match crate::intake::spool_dir(&spec.scratch) {
        Ok(d) => d,
        Err(e) => return job.finish(JobState::Failed, Some(ScanError::Intake(e.to_string()))),
    };
    let path = dir.join(&name);
    let resolution = spec.settings.resolution;
    let p2 = path.clone();
    let built = tokio::task::spawn_blocking(move || crate::pdf::write_pdf(&pages, resolution, &p2)).await;
    // The pages and the PDF document are gone (moved into the closure above): release the
    // shared memory for other jobs.
    drop(memory);
    match built {
        // PR-340: the written PDF is the last word on the page count.
        Ok(Ok(n)) if n > spec.limits.max_pages => {
            let _ = std::fs::remove_dir_all(&dir);
            return job.finish(JobState::Failed, Some(ScanError::TooManyPages(spec.limits.max_pages)));
        }
        Ok(Ok(n)) => job.update(|v| v.pages = n),
        Ok(Err(e)) => {
            let _ = std::fs::remove_dir_all(&dir);
            return job.finish(JobState::Failed, Some(e));
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return job.finish(JobState::Failed, Some(ScanError::Pdf(e.to_string())));
        }
    }
    // Last chance to cancel: the hand-over is the commit point.
    if !job.commit() {
        let _ = std::fs::remove_dir_all(&dir);
        return job.finish(JobState::Cancelled, Some(ScanError::Cancelled));
    }
    let doc = IntakeDoc {
        path: path.clone(),
        filename: name,
        title: spec.title.clone(),
        owner_id: spec.user_id,
        source: pl_consumer::DocumentSource::WebUI,
        // one id for all attempts: a repeated hand-over cannot import the scan twice
        task_id: Some(Uuid::new_v4()),
    };
    // PR-414: the paper is already scanned – a short queue/database outage must not cost the
    // scan, and a file that may already belong to a queued task must not be removed.
    match crate::intake::hand_over(spec.intake.as_ref(), doc, spec.handover.attempts, spec.handover.delay).await {
        Handover::Queued(task_id) => {
            tracing::info!(target: "paperrust.scan", scanner = spec.scanner_id, user = spec.user_id, pages = job.view().pages, task = %task_id, "scan handed to consumer");
            job.update(|v| v.task_id = Some(task_id));
            job.finish(JobState::Done, None);
        }
        Handover::NotQueued(e) => {
            tracing::error!(target: "paperrust.scan", scanner = spec.scanner_id, user = spec.user_id, error = %e, "scan could not be handed to the consumer, file removed");
            crate::intake::discard(&path);
            job.finish(JobState::Failed, Some(ScanError::Intake(e)));
        }
        Handover::Unknown(e) => {
            tracing::error!(target: "paperrust.scan", scanner = spec.scanner_id, user = spec.user_id, error = %e, file = %path.display(), "hand-over of the scan has an unknown outcome, file kept");
            job.finish(
                JobState::Failed,
                Some(ScanError::Intake(format!("{e}; it is unknown whether the scan was queued, the scanned file was kept on the server"))),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn limits_from_lookup() {
        let d = Limits::from_lookup(get(&[])).unwrap();
        assert_eq!(d, Limits { max_pages: 500, max_job_bytes: 1024 * 1024 * 1024, max_total_bytes: 2 * 1024 * 1024 * 1024 });
        assert_eq!(d, Limits::default());
        assert_eq!(Limits::from_lookup(get(&[(SETTING_MAX_JOB_MB, " ")])).unwrap(), d);
        assert_eq!(Limits::from_lookup(get(&[(SETTING_MAX_JOB_MB, "256")])).unwrap().max_job_bytes, 256 * 1024 * 1024);
        for bad in ["0", "-1", "abc", "65537", "1.5"] {
            assert!(Limits::from_lookup(get(&[(SETTING_MAX_JOB_MB, bad)])).is_err(), "{bad}");
        }
        // PR-341: the shared budget follows the job limit unless set explicitly
        let l = Limits::from_lookup(get(&[(SETTING_MAX_JOB_MB, "256")])).unwrap();
        assert_eq!(l.max_total_bytes, 512 * 1024 * 1024);
        let l = Limits::from_lookup(get(&[(SETTING_MAX_JOB_MB, "256"), (SETTING_MAX_TOTAL_MB, "300")])).unwrap();
        assert_eq!((l.max_job_bytes, l.max_total_bytes), (256 * 1024 * 1024, 300 * 1024 * 1024));
        for bad in ["0", "-1", "abc", "1048577"] {
            assert!(Limits::from_lookup(get(&[(SETTING_MAX_TOTAL_MB, bad)])).is_err(), "{bad}");
        }
    }

    /// PR-341: jobs share the budget; a reservation gives everything back when dropped.
    #[test]
    fn memory_budget_is_shared_and_released() {
        let b = Arc::new(MemoryBudget::new(100));
        let mut a = b.reserve();
        let mut c = b.reserve();
        assert!(a.grow(60));
        assert!(!c.grow(41), "over the shared limit");
        assert_eq!((b.used(), b.available(), c.bytes()), (60, 40, 0));
        assert!(c.grow(40));
        assert!(!a.grow(1));
        drop(a);
        assert_eq!((b.used(), b.available()), (40, 60));
        assert!(c.grow(60));
        drop(c);
        assert_eq!(b.used(), 0);
        // never an overflow
        let mut d = b.reserve();
        assert!(!d.grow(u64::MAX));
        // a lowered limit only affects new charges
        assert!(d.grow(90));
        b.set_max(50);
        assert_eq!(b.available(), 0);
        assert!(!d.grow(1));
        assert_eq!(HandoverPolicy::default(), HandoverPolicy { attempts: 5, delay: Duration::from_secs(2) });
    }

    #[test]
    fn limit_errors_have_own_codes() {
        assert_eq!(ScanError::TooManyPages(500).code(), "too_many_pages");
        assert_eq!(ScanError::JobTooLarge(1024 * 1024 * 1024).code(), "job_too_large");
        assert_eq!(ScanError::JobTooLarge(1024 * 1024 * 1024).to_string(), "scan is larger than 1024 MiB in total; nothing was imported");
        assert_eq!(ScanError::JobTooLarge(10).to_string(), "scan is larger than 1 MiB in total; nothing was imported");
    }
}
