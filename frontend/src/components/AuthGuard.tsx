'use client';

import React, { useState, useEffect } from 'react';
import Link from 'next/link';
import { usePathname, useRouter } from 'next/navigation';
import { ShieldAlert, ArrowLeft } from 'lucide-react';
import { getStoredSession, UserSession } from '../lib/auth';
import { canAccessRoute } from '../lib/permissions';
import DashboardLoadingOverlay from './DashboardLoadingOverlay';

export default function AuthGuard({ children }: { children: React.ReactNode }) {
  const [session, setSession] = useState<UserSession | null>(null);
  const [isCheckingAuth, setIsCheckingAuth] = useState(true);
  const router = useRouter();
  const pathname = usePathname();

  useEffect(() => {
    const currentSession = getStoredSession();
    setSession(currentSession);
    setIsCheckingAuth(false);

    if (!currentSession) {
      router.push('/login');
    }
  }, [router]);

  if (isCheckingAuth || !session) {
    return <DashboardLoadingOverlay />;
  }

  if (!canAccessRoute(session, pathname)) {
    return (
      <div
        style={{
          minHeight: '60vh',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '24px',
        }}
      >
        <div
          className="card-elevated"
          style={{
            maxWidth: '460px',
            width: '100%',
            padding: '32px',
            textAlign: 'center',
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: '14px',
          }}
        >
          <div
            style={{
              width: '52px',
              height: '52px',
              borderRadius: '14px',
              backgroundColor: 'rgba(244, 63, 94, 0.12)',
              color: 'var(--accent-rose)',
              display: 'grid',
              placeItems: 'center',
            }}
          >
            <ShieldAlert size={26} />
          </div>
          <h2 style={{ margin: 0, fontSize: '1.125rem', fontWeight: 700, color: 'var(--text-primary)' }}>
            Akses Ditolak (403)
          </h2>
          <p style={{ margin: 0, fontSize: '0.85rem', color: 'var(--text-secondary)', lineHeight: 1.5 }}>
            Akun Anda tidak memiliki hak akses untuk membuka halaman ini. Hubungi administrator jika Anda memerlukan izin tambahan.
          </p>
          <Link href="/" className="btn btn-primary" style={{ marginTop: '6px' }}>
            <ArrowLeft size={16} />
            Kembali ke Ringkasan
          </Link>
        </div>
      </div>
    );
  }

  return <>{children}</>;
}
