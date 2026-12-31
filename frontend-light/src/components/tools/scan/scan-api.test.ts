import { describe, expect, it } from 'vitest'
import { ApiError } from '../../../api/v1'
import en from '../../../../i18n/en-US.json'
import { choices, collectByDefault, collectFor, parseDefaults, pickColor, pickResolution, defaultResolution, effectiveSource, ERROR_KEYS, errorCode, fieldMessage, formatFingerprint, isFinished, smtpHost, usesHttps, type Capabilities } from './scan-api'

const caps: Capabilities = {
  scanner: 1,
  make_and_model: 'HP OfficeJet Pro 9010 series',
  state: 'Idle',
  adf_state: 'ScannerAdfLoaded',
  sources: [
    { source: 'flatbed', color_modes: ['bw', 'grayscale', 'color'], resolutions: [75, 100, 200, 300, 600, 1200], formats: [], max_width: 2550, max_height: 3508 },
    { source: 'adf', color_modes: ['bw', 'grayscale', 'color'], resolutions: [75, 100, 200, 300], formats: [], max_width: 2550, max_height: 4200 },
    { source: 'adf_duplex', color_modes: ['grayscale', 'color'], resolutions: [75, 100, 200, 300], formats: [], max_width: 2550, max_height: 4200 },
  ],
}

describe('scanner certificate (PR-168) and server load (PR-341)', () => {
  it('has a text for the new error codes', () => {
    for (const code of ['server_busy', 'certificate_changed', 'certificate_unconfirmed']) {
      expect((en as Record<string, string>)[ERROR_KEYS[code]]).toBeTruthy()
    }
    expect(errorCode(new ApiError(502, '/x', { code: 'certificate_changed', detail: 'x' }))).toBe('certificate_changed')
  })

  it('shows a certificate only for https scanners, fingerprint in groups of four', () => {
    expect(usesHttps({ base_url: 'https://192.0.2.20/' })).toBe(true)
    expect(usesHttps({ base_url: 'http://192.0.2.20/' })).toBe(false)
    expect(usesHttps({})).toBe(false)
    expect(formatFingerprint('abcdef0123')).toBe('abcd ef01 23')
    expect(formatFingerprint(null)).toBe('')
  })
})

describe('scan helpers', () => {
  it('builds choices from capabilities', () => {
    const c = choices(caps, 'flatbed')
    expect(c.sources).toEqual(['adf', 'flatbed'])
    expect(c.duplex).toBe(true)
    expect(c.resolutions).toContain(1200)
    expect(choices(caps, 'adf_duplex').colors).toEqual(['grayscale', 'color'])
    expect(choices(null, 'adf')).toEqual({ sources: [], duplex: false, resolutions: [], colors: [] })
  })

  it('combines source and duplex', () => {
    expect(effectiveSource('adf', true)).toBe('adf_duplex')
    expect(effectiveSource('flatbed', true)).toBe('flatbed')
    expect(effectiveSource('adf', false)).toBe('adf')
  })

  it('collects pages by default only from the glass', () => {
    expect((['flatbed', 'adf', 'adf_duplex'] as const).map(collectByDefault)).toEqual([true, false, false])
  })

  it('picks a default resolution', () => {
    expect(defaultResolution([75, 150, 300, 600])).toBe(300)
    expect(defaultResolution([100, 200, 600])).toBe(200)
    expect(defaultResolution([600, 1200])).toBe(600)
    expect(defaultResolution([])).toBeUndefined()
  })

  it('reads the saved defaults and drops malformed values', () => {
    const d = { scanner: 2, source: 'flatbed', duplex: false, resolution: 200, color: 'grayscale', collect: false }
    expect(parseDefaults(d)).toEqual(d)
    expect(parseDefaults({ ...d, scanner: '2', source: 'x', color: 'toString', resolution: null })).toEqual({ duplex: false, collect: false })
    for (const raw of [undefined, null, 'x', 1]) expect(parseDefaults(raw)).toEqual({})
  })

  it('uses a saved default only where the scanner supports it', () => {
    expect(pickColor(['bw', 'grayscale', 'color'], undefined, 'grayscale')).toBe('grayscale')
    expect(pickColor(['bw', 'grayscale', 'color'], 'bw', 'grayscale')).toBe('bw')
    expect(pickColor(['bw', 'color'], undefined, 'grayscale')).toBe('color')
    expect(pickColor(['bw'], undefined, 'grayscale')).toBe('bw')
    expect(pickColor([])).toBe('color')
    expect(pickResolution([100, 200, 300], undefined, 200)).toBe(200)
    expect(pickResolution([100, 300], undefined, 200)).toBe(300)
    expect(collectFor('flatbed', { source: 'flatbed', collect: false })).toBe(false)
    expect(collectFor('adf', { source: 'flatbed', collect: true })).toBe(false)
    expect(collectFor('flatbed', {})).toBe(true)
  })

  it('reads error codes and field messages', () => {
    expect(errorCode(new ApiError(409, '/x', { code: 'busy', detail: 'scanner is busy' }))).toBe('busy')
    expect(errorCode({ code: 'jam', message: 'paper jam' })).toBe('jam')
    expect(errorCode(new Error('x'))).toBe('protocol')
    expect(fieldMessage(new ApiError(400, '/x', { url: ['No eSCL scanner found.'] }))).toBe('No eSCL scanner found.')
    expect(isFinished('done') && isFinished('failed') && isFinished('cancelled') && !isFinished('scanning') && !isFinished('waiting')).toBe(true)
  })

  it('maps every server error code (ScanError::code) to an existing text', () => {
    const codes = ['unreachable', 'busy', 'adf_empty', 'jam', 'cancelled', 'unsupported', 'protocol', 'too_large', 'too_many_pages', 'job_too_large', 'pdf', 'intake', 'job_unknown']
    const catalog = en as Record<string, string>
    for (const c of codes) {
      expect(ERROR_KEYS[c], c).toBeDefined()
      expect(catalog[ERROR_KEYS[c]], ERROR_KEYS[c]).toBeTruthy()
    }
  })

  it('formats the SMTP address', () => {
    expect(smtpHost({ enabled: true, listen: '0.0.0.0:2525', port: 2525, tls: false, require_tls: false, implicit_tls: false, max_mb: 50, error: null }, 'nas.local')).toBe('nas.local:2525')
    expect(smtpHost(null, 'nas.local')).toBe('nas.local')
  })
})
