// Sidebar: collapsed to the icon rail by the user, width set by dragging, groups opened.
// Stored per browser; storage may be missing or throw (private mode, blocked site data) – then the defaults apply.

export const NAV_COLLAPSED_KEY = 'paperrust.design2.navCollapsed'
export const NAV_WIDTH_KEY = 'paperrust.design2.navWidth'
/** + id of the group (lib/nav-sections.ts) with a capital letter, e.g. …navAttributes */
export const navGroupKey = (id: string) => `paperrust.design2.nav${id[0].toUpperCase()}${id.slice(1)}`

/** Width of the sidebar in px (default = --d2-nav-w in tokens.css) */
export const NAV_WIDTH = { min: 160, default: 200, max: 360 } as const

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

function defaultStore(): Store | null {
  try {
    return typeof localStorage !== 'undefined' ? localStorage : null
  } catch {
    return null
  }
}

function readFlag(key: string, store: Store | null): boolean {
  try {
    return store?.getItem(key) === '1'
  } catch {
    return false
  }
}
function writeFlag(key: string, on: boolean, store: Store | null): void {
  try {
    if (on) store?.setItem(key, '1')
    else store?.removeItem(key)
  } catch {}
}

export const readNavCollapsed = (store: Store | null = defaultStore()) => readFlag(NAV_COLLAPSED_KEY, store)
export const writeNavCollapsed = (collapsed: boolean, store: Store | null = defaultStore()) => writeFlag(NAV_COLLAPSED_KEY, collapsed, store)
export const readGroupOpen = (id: string, store: Store | null = defaultStore()) => readFlag(navGroupKey(id), store)
export const writeGroupOpen = (id: string, open: boolean, store: Store | null = defaultStore()) => writeFlag(navGroupKey(id), open, store)

/** Whole px within the limits; anything that is not a number = default */
export function clampNavWidth(w: number): number {
  if (!Number.isFinite(w)) return NAV_WIDTH.default
  return Math.min(NAV_WIDTH.max, Math.max(NAV_WIDTH.min, Math.round(w)))
}

export function readNavWidth(store: Store | null = defaultStore()): number {
  try {
    return clampNavWidth(parseInt(store?.getItem(NAV_WIDTH_KEY) ?? '', 10))
  } catch {
    return NAV_WIDTH.default
  }
}

export function writeNavWidth(w: number, store: Store | null = defaultStore()): void {
  try {
    if (w === NAV_WIDTH.default) store?.removeItem(NAV_WIDTH_KEY)
    else store?.setItem(NAV_WIDTH_KEY, String(w))
  } catch {}
}

/** Sidebar shown as icon rail: tablet width (unless opened there for now), or collapsed by the user;
 *  never on the phone (drawer) */
export function isRail(mobile: boolean, compact: boolean, collapsed: boolean, compactOpen = false): boolean {
  return !mobile && (compact ? !compactOpen : collapsed)
}
