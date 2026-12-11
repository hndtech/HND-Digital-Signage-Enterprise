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

export const ROUTE_PERMISSIONS: Array<{ prefix: string; permissions: string[] }> = [
  { prefix: '/studio/schedules', permissions: ['can_view_schedules', 'can_manage_schedules'] },
  { prefix: '/studio/layouts', permissions: ['can_view_layouts', 'can_manage_layouts'] },
  { prefix: '/studio/media', permissions: ['can_view_media', 'can_manage_media'] },
  { prefix: '/studio/components/playlists', permissions: ['can_view_playlists', 'can_manage_playlists'] },
  {
    prefix: '/studio/components/ticket',
    permissions: [
      'can_view_queue',
      'can_manage_queue',
      'can_view_counter',
      'can_operate_counter',
      'can_view_queue_display',
      'can_manage_queue_display',
    ],
  },
  { prefix: '/studio/components/ticker', permissions: ['can_view_tickers', 'can_manage_tickers'] },
  { prefix: '/studio/components/clock', permissions: ['can_view_clocks', 'can_manage_clocks'] },
  { prefix: '/studio/components/webview', permissions: ['can_view_webviews', 'can_manage_webviews'] },
  { prefix: '/studio/components/album', permissions: ['can_view_albums', 'can_manage_albums'] },
  { prefix: '/studio/components/livestream', permissions: ['can_view_live_streams', 'can_manage_live_streams'] },
  {
    prefix: '/studio/components',
    permissions: [
      'can_view_playlists',
      'can_manage_playlists',
      'can_view_queue',
      'can_manage_queue',
      'can_view_counter',
      'can_operate_counter',
      'can_view_tickers',
      'can_manage_tickers',
      'can_view_clocks',
      'can_manage_clocks',
      'can_view_webviews',
      'can_manage_webviews',
      'can_view_albums',
      'can_manage_albums',
      'can_view_live_streams',
      'can_manage_live_streams',
    ],
  },
  {
    prefix: '/hardware/displays',
    permissions: [
      'can_view_devices',
      'can_manage_devices',
      'can_pair_devices',
      'can_view_display_groups',
      'can_manage_display_groups',
    ],
  },
  {
    prefix: '/hardware/iot',
    permissions: ['can_view_iot', 'can_manage_iot', 'can_view_devices', 'can_manage_devices'],
  },
  {
    prefix: '/iam/identity',
    permissions: [
      'can_view_corporations',
      'can_manage_corporations',
      'can_view_branches',
      'can_manage_branches',
      'can_view_users',
      'can_manage_users',
      'can_manage_iam',
    ],
  },
  {
    prefix: '/iam/roles',
    permissions: [
      'can_view_roles',
      'can_manage_roles',
      'can_view_role_groups',
      'can_manage_role_groups',
      'can_manage_iam',
    ],
  },
  {
    prefix: '/system/apk',
    permissions: ['can_view_app_updates', 'can_manage_app_updates', 'can_view_devices', 'can_manage_devices'],
  },
];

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
  return hasAnyPermission(session, match.permissions);
}

export function useCan(codes: string[]): boolean {
  const [allowed, setAllowed] = useState(false);

  useEffect(() => {
    setAllowed(hasAnyPermission(getStoredSession(), codes));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [codes.join(',')]);

  return allowed;
}
