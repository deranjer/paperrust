// Scanner integration (PaperRust extension): API /api/x-scan/… (crates/pl-scan/src/api.rs) and pure helpers
// for the pages "Scan" (tools/scan) and "Scanners" (tools/scanners).
import { withPrefix } from '../../../lib/script-prefix'
import { api } from '../../../api/client'
import { ApiError } from '../../../api/v1'

export type SourceId = 'flatbed' | 'adf' | 'adf_duplex'
export type ColorId = 'color' | 'grayscale' | 'bw'
export type JobStateId = 'scanning' | 'waiting' | 'processing' | 'done' | 'failed' | 'cancelled'

export interface Scanner {
  id: number
  name: string
  model: string | null
  base_url?: string
  uuid?: string | null
  /** superusers only: fingerprint of the certificate confirmed for an https scanner, null = none confirmed */
  tls_fingerprint?: string | null
}

export interface SourceCaps {
  source: SourceId
  color_modes: ColorId[]
  resolutions: number[]
  formats: string[]
  max_width: number
  max_height: number
}

export interface Capabilities {
  scanner: number
  make_and_model: string | null
  sources: SourceCaps[]
  state: string | null
  adf_state: string | null
}

/** A page the job keeps, in the order of the document. */
export interface HeldPage {
  /** stays the same when other pages are removed; a page scanned again gets a new one */
  id: number
  /** picture (pagePicture): they follow one by one after a scan; 'none' = cannot be shown */
  preview: 'pending' | 'ready' | 'none'
  /** can be removed or scanned again (not the pages of a multi-page PDF from the device) */
  single: boolean
}

export interface ScanJob {
  id: string
  scanner: number
  source: SourceId
  state: JobStateId
  pages: number
  /** the pages kept so far, without those of a running scan */
  held: HeldPage[]
  /** id of the held page that is being scanned again */
  rescanning: number | null
  /** collects several scans into one document; 'waiting' = pages are held until more are added or it is finished */
  hold: boolean
  error: { code: string; message: string } | null
  task_id: string | null
  created: string
}

export interface Found {
  name: string
  base_url: string
  model: string | null
  uuid: string | null
  tls: boolean
  known: boolean
}

export interface Device {
  id: number
  name: string
  token_hint: string
  owner_id: number
  owner_username: string | null
  allowed_ips: string
  created: string
  revoked_at: string | null
  last_used: string | null
  last_ip: string | null
  documents_received: number
  token?: string
}

export interface SmtpInfo {
  enabled: boolean
  listen: string | null
  port: number | null
  tls: boolean
  require_tls: boolean
  implicit_tls: boolean
  /** unencrypted logins/documents were explicitly allowed (PAPERRUST_SMTP_INTAKE_ALLOW_PLAINTEXT) */
  allow_plaintext?: boolean
  max_mb: number | null
  error: string | null
}

interface List<T> {
  count: number
  results: T[]
}

const BASE = withPrefix('/api/x-scan')

export const listScanners = () => api.get<List<Scanner>>(`${BASE}/scanners/`).then((r) => r.results)
export const capabilities = (id: number) => api.get<Capabilities>(`${BASE}/scanners/${id}/capabilities/`)
export const addScanner = (url: string, name?: string) => api.request<Scanner>('POST', `${BASE}/scanners/`, name ? { url, name } : { url })
export const renameScanner = (id: number, name: string) => api.request<Scanner>('PATCH', `${BASE}/scanners/${id}/`, { name })
/** Bind the scanner to the certificate it presents now (PATCH {"accept_certificate": true}, superuser). */
export const acceptCertificate = (id: number) => api.request<Scanner>('PATCH', `${BASE}/scanners/${id}/`, { accept_certificate: true })
export const deleteScanner = (id: number) => api.request<void>('DELETE', `${BASE}/scanners/${id}/`)
export const discover = () => api.get<List<Found> & { error?: string }>(`${BASE}/discover/`)

export interface ScanRequest {
  scanner: number
  source: SourceId
  resolution?: number
  color_mode?: ColorId
  title?: string
  /** keep the pages and wait for more (addPages, finishJob) instead of saving right after the scan */
  hold?: boolean
}
export const startScan = (req: ScanRequest) => api.request<ScanJob>('POST', `${BASE}/jobs/`, req)
/** Own jobs that are not over, oldest first (picked up again after a reload). */
export const listJobs = () => api.get<List<ScanJob>>(`${BASE}/jobs/`).then((r) => r.results)
export const getJob = (id: string) => api.get<ScanJob>(`${BASE}/jobs/${id}/`)
export const cancelJob = (id: string) => api.request<{ cancel_requested: boolean; job: ScanJob }>('POST', `${BASE}/jobs/${id}/cancel/`)
/** Scan again with the same settings and append the pages to a waiting job. */
export const addPages = (id: string) => api.request<ScanJob>('POST', `${BASE}/jobs/${id}/pages/`)
/** Address of the small picture of a held page (HeldPage.id, as for the next two). */
export const pagePicture = (id: string, page: number) => `${BASE}/jobs/${id}/pages/${page}/`
/** Take a page out of a waiting job; without its last page the job is over. */
export const removePage = (id: string, page: number) => api.request<ScanJob>('DELETE', `${BASE}/jobs/${id}/pages/${page}/`)
/** Scan a page of a waiting job again; the new page takes its place. */
export const rescanPage = (id: string, page: number) => api.request<ScanJob>('POST', `${BASE}/jobs/${id}/pages/${page}/rescan/`)
/** No more pages: one document from the pages of a waiting job. */
export const finishJob = (id: string) => api.request<ScanJob>('POST', `${BASE}/jobs/${id}/finish/`)

export const listDevices = () => api.get<List<Device> & { smtp: SmtpInfo }>(`${BASE}/devices/`)
export const createDevice = (name: string, owner: number, allowed_ips: string) => api.request<Device>('POST', `${BASE}/devices/`, { name, owner, allowed_ips })
export const revokeDevice = (id: number) => api.request<{ revoked: boolean }>('POST', `${BASE}/devices/${id}/revoke/`)
export const deleteDevice = (id: number) => api.request<void>('DELETE', `${BASE}/devices/${id}/`)

/** i18n key per error code of the server (ScanError::code). */
export const ERROR_KEYS: Record<string, string> = {
  unreachable: 'scan.error_unreachable',
  busy: 'scan.error_busy',
  adf_empty: 'scan.error_adf_empty',
  jam: 'scan.error_jam',
  cancelled: 'scan.error_cancelled',
  unsupported: 'scan.error_unsupported',
  protocol: 'scan.error_protocol',
  too_large: 'scan.error_too_large',
  too_many_pages: 'scan.error_too_many_pages',
  job_too_large: 'scan.error_job_too_large',
  pdf: 'scan.error_pdf',
  intake: 'scan.error_intake',
  server_busy: 'scan.error_server_busy',
  certificate_changed: 'scan.error_certificate_changed',
  certificate_unconfirmed: 'scan.error_certificate_unconfirmed',
  job_unknown: 'scan.error_job_unknown',
  one_sheet: 'scan.error_one_sheet',
}

/** Does the scanner use https (only then a certificate is bound to it)? */
export const usesHttps = (s: Pick<Scanner, 'base_url'>) => /^https:/i.test(s.base_url ?? '')

/** Fingerprint in groups of four characters, easier to compare with the device's display or web page. */
export function formatFingerprint(fp: string | null | undefined): string {
  return (fp ?? '').replace(/(.{4})(?=.)/g, '$1 ')
}

/** Error code from an API response or a job. */
export function errorCode(e: unknown): string {
  if (e instanceof ApiError && e.body && typeof e.body === 'object' && 'code' in e.body) return String((e.body as { code: unknown }).code)
  if (e && typeof e === 'object' && 'code' in e) return String((e as { code: unknown }).code)
  return 'protocol'
}

/** First field message of a DRF validation response (e.g. {"url": ["…"]}). */
export function fieldMessage(e: unknown): string {
  if (e instanceof ApiError && e.body && typeof e.body === 'object') {
    for (const v of Object.values(e.body as Record<string, unknown>)) {
      if (Array.isArray(v) && v.length) return String(v[0])
      if (typeof v === 'string') return v
    }
  }
  return e instanceof Error ? e.message : String(e)
}

export const SOURCE_KEYS: Record<SourceId, string> = {
  flatbed: 'scan.source_flatbed',
  adf: 'scan.source_adf',
  adf_duplex: 'scan.source_adf_duplex',
}

export const COLOR_KEYS: Record<ColorId, string> = {
  color: 'scan.color_color',
  grayscale: 'scan.color_grayscale',
  bw: 'scan.color_bw',
}

/** Selection from the capabilities: source (feeder before glass), duplex as switch, valid values. */
export interface Choice {
  sources: SourceId[] // without adf_duplex (duplex is a switch)
  duplex: boolean
  resolutions: number[]
  colors: ColorId[]
}

export function choices(caps: Capabilities | null, source: SourceId): Choice {
  const all = caps?.sources ?? []
  const has = (s: SourceId) => all.some((c) => c.source === s)
  const sources = (['adf', 'flatbed'] as SourceId[]).filter(has)
  const sc = all.find((c) => c.source === source) ?? all.find((c) => c.source === 'adf') ?? all[0]
  return {
    sources,
    duplex: has('adf_duplex'),
    resolutions: sc?.resolutions ?? [],
    colors: sc?.color_modes ?? [],
  }
}

/** Effective source from selection + duplex switch. */
export function effectiveSource(source: SourceId, duplex: boolean): SourceId {
  return source === 'adf' && duplex ? 'adf_duplex' : source
}

/** Default resolution: 300, otherwise the next smaller one, otherwise the smallest. */
export function defaultResolution(list: number[]): number | undefined {
  if (!list.length) return undefined
  if (list.includes(300)) return 300
  const lower = list.filter((r) => r < 300)
  return lower.length ? lower[lower.length - 1] : list[0]
}

/** Collect several pages by default? The glass takes one side at a time, the feeder the whole stack. */
export const collectByDefault = (s: SourceId) => s === 'flatbed'

/** The user's own defaults for the scan form (ui_settings `paperrust.scan.defaults`). */
export const SCAN_DEFAULTS_KEY = 'paperrust:scan:defaults'

export interface ScanDefaults {
  scanner?: number
  source?: 'adf' | 'flatbed'
  duplex?: boolean
  resolution?: number
  color?: ColorId
  collect?: boolean
}

/** Read stored defaults; unknown or malformed values are left out. */
export function parseDefaults(raw: unknown): ScanDefaults {
  if (!raw || typeof raw !== 'object') return {}
  const v = raw as Record<string, unknown>
  const d: ScanDefaults = {}
  if (typeof v.scanner === 'number') d.scanner = v.scanner
  if (v.source === 'adf' || v.source === 'flatbed') d.source = v.source
  if (typeof v.duplex === 'boolean') d.duplex = v.duplex
  if (typeof v.resolution === 'number') d.resolution = v.resolution
  if (typeof v.color === 'string' && Object.hasOwn(COLOR_KEYS, v.color)) d.color = v.color as ColorId
  if (typeof v.collect === 'boolean') d.collect = v.collect
  return d
}

/** First color mode of `wanted` the source supports, otherwise color, otherwise its first one. */
export function pickColor(list: ColorId[], ...wanted: (ColorId | undefined)[]): ColorId {
  return [...wanted, 'color' as const].find((c) => c !== undefined && list.includes(c)) ?? list[0] ?? 'color'
}

/** First resolution of `wanted` the source supports, otherwise the built-in default. */
export function pickResolution(list: number[], ...wanted: (number | undefined)[]): number | undefined {
  return wanted.find((r) => r !== undefined && list.includes(r)) ?? defaultResolution(list)
}

/** Collect pages for this source? The stored choice counts only for the source it was saved with. */
export const collectFor = (s: SourceId, d: ScanDefaults) => (d.source === s ? d.collect : undefined) ?? collectByDefault(s)

export const isFinished = (s: JobStateId) => s === 'done' || s === 'failed' || s === 'cancelled'

/** SMTP address for the instructions: host name of the page + port. */
export function smtpHost(info: SmtpInfo | null, hostname: string): string {
  return info?.port ? `${hostname}:${info.port}` : hostname
}
