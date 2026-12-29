import { expect, it } from 'vitest'
import { visibleSections, type Viewer } from '../manage/sections'
import host from '../manage/ManageHost.svelte?raw'
import { NAV_GROUPS, SECTION_DEFS } from './nav-sections'

const v = (perms: string[], admin = false): Viewer => ({ can: (p, a) => perms.includes(`${a}:${p}`), admin, rolesMode: 'custom' })
const groups = (x: Viewer) => [...new Set(visibleSections(SECTION_DEFS, x).map((s) => s.area))]

it('every page has one entry, a group in the sidebar and a component', () => {
  const paths = SECTION_DEFS.map((s) => s.path)
  expect(new Set(paths).size).toBe(paths.length)
  for (const s of SECTION_DEFS) {
    expect(NAV_GROUPS.some((g) => g.area === s.area), s.path).toBe(true)
    expect(host, s.path).toMatch(new RegExp(`^    '?${s.path}'?: `, 'm'))
  }
})
it('groups appear by permission only', () => {
  expect(groups(v([]))).toEqual([])
  expect(groups(v(['view:tag']))).toEqual(['attributes'])
  expect(groups(v(['delete:document']))).toEqual(['order'])
  // users and configuration stay reserved for administrators
  expect(groups(v(['view:user', 'view:applicationconfiguration']))).toEqual([])
  expect(groups(v([], true))).toEqual(['system'])
})
