'use client';

import { useEffect, useState } from 'react';
import { getStoredSession } from './auth';
import type { UserSession } from './services/iam/types';

export function hasPermission(session: UserSession | null | undefined, code: string): boolean {
  if (!session) return false;
  const perms = session.effectivePermissions || [];
  return perms.includes('can_all_access') || perms.includes(code);
}

export function hasAnyPermission(
  session: UserSession | null | undefined,
  codes?: string[],
): boolean {
  if (!codes || codes.length === 0) return true;
  if (!session) return false;
  const perms = session.effectivePermissions || [];
  if (perms.includes('can_all_access')) return true;
  return codes.some((code) => perms.includes(code));
}

export function useCan(codes: string[]): boolean {
  const [allowed, setAllowed] = useState(false);

  useEffect(() => {
    setAllowed(hasAnyPermission(getStoredSession(), codes));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [codes.join(',')]);

  return allowed;
}

export const ROUTE_PERMISSIONS: Array<{ prefix: string; read: string[]; write: string[] }> = [
  { prefix: '/studio/schedules', read: ['can_view_schedules'], write: ['can_manage_schedules'] },
  { prefix: '/studio/layouts', read: ['can_view_layouts'], write: ['can_manage_layouts'] },
  { prefix: '/studio/media', read: ['can_view_media'], write: ['can_manage_media'] },
  { prefix: '/studio/playlists', read: ['can_view_playlists'], write: ['can_manage_playlists'] },
  { prefix: '/studio/components/playlists', read: ['can_view_playlists'], write: ['can_manage_playlists'] },
  {
    prefix: '/studio/components/ticket',
    read: ['can_view_queue', 'can_view_counter', 'can_view_queue_display'],
    write: ['can_manage_queue', 'can_operate_counter', 'can_manage_queue_display'],
  },
  { prefix: '/studio/components/ticker', read: ['can_view_tickers'], write: ['can_manage_tickers'] },
  { prefix: '/studio/components/clock', read: ['can_view_clocks'], write: ['can_manage_clocks'] },
  { prefix: '/studio/components/webview', read: ['can_view_webviews'], write: ['can_manage_webviews'] },
  { prefix: '/studio/components/album', read: ['can_view_albums'], write: ['can_manage_albums'] },
  { prefix: '/studio/components/livestream', read: ['can_view_live_streams'], write: ['can_manage_live_streams'] },
  {
    prefix: '/studio/components',
    read: [
      'can_view_playlists',
      'can_view_queue',
      'can_view_counter',
      'can_view_tickers',
      'can_view_clocks',
      'can_view_webviews',
      'can_view_albums',
      'can_view_live_streams',
    ],
    write: [
      'can_manage_playlists',
      'can_manage_queue',
      'can_operate_counter',
      'can_manage_tickers',
      'can_manage_clocks',
      'can_manage_webviews',
      'can_manage_albums',
      'can_manage_live_streams',
    ],
  },
  {
    prefix: '/hardware/displays/groups',
    read: ['can_view_display_groups', 'can_view_devices'],
    write: ['can_manage_display_groups', 'can_manage_devices'],
  },
  {
    prefix: '/hardware/groups',
    read: ['can_view_display_groups', 'can_view_devices'],
    write: ['can_manage_display_groups', 'can_manage_devices'],
  },
  {
    prefix: '/hardware/displays',
    read: ['can_view_devices', 'can_view_display_groups'],
    write: ['can_manage_devices', 'can_pair_devices', 'can_manage_display_groups'],
  },
  {
    prefix: '/hardware/iot',
    read: ['can_view_iot', 'can_view_devices'],
    write: ['can_manage_iot', 'can_manage_devices'],
  },
  {
    prefix: '/iam/identity/corporations',
    read: ['can_view_corporations', 'can_manage_iam'],
    write: ['can_manage_corporations', 'can_manage_iam'],
  },
  {
    prefix: '/iam/identity/branches',
    read: ['can_view_branches', 'can_manage_iam'],
    write: ['can_manage_branches', 'can_manage_iam'],
  },
  {
    prefix: '/iam/identity',
    read: ['can_view_corporations', 'can_view_branches', 'can_view_users', 'can_manage_iam'],
    write: ['can_manage_corporations', 'can_manage_branches', 'can_manage_users', 'can_manage_iam'],
  },
  {
    prefix: '/iam/roles',
    read: ['can_view_roles', 'can_view_role_groups', 'can_manage_iam'],
    write: ['can_manage_roles', 'can_manage_role_groups', 'can_manage_iam'],
  },
  {
    prefix: '/system/apk',
    read: ['can_view_app_updates', 'can_view_devices'],
    write: ['can_manage_app_updates', 'can_manage_devices'],
  },
];

export function getRoutePermissions(href: string): string[] | undefined {
  const match = ROUTE_PERMISSIONS.find(
    (r) => href === r.prefix || href.startsWith(`${r.prefix}/`),
  );
  if (!match) return undefined;
  return [...match.read, ...match.write];
}

function isWriteRoute(pathname: string): boolean {
  return (
    pathname.endsWith('/create') ||
    pathname.includes('/create/') ||
    pathname.endsWith('/edit') ||
    pathname.includes('/edit/') ||
    pathname.startsWith('/studio/schedules/assign/') ||
    pathname === '/hardware/iot/approval'
  );
}

export function canAccessRoute(
  session: UserSession | null | undefined,
  pathname: string | null | undefined,
): boolean {
  if (!session) return false;
  if (!pathname || pathname === '/') return true;
  const match = ROUTE_PERMISSIONS.find(
    (r) => pathname === r.prefix || pathname.startsWith(`${r.prefix}/`),
  );
  if (!match) return true;
  if (isWriteRoute(pathname)) {
    return hasAnyPermission(session, match.write);
  }
  return hasAnyPermission(session, [...match.read, ...match.write]);
}
