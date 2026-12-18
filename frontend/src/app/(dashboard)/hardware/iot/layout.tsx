'use client';

import React, { useEffect, useState } from 'react';
import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { CheckCircle2, Cpu } from 'lucide-react';
import { listIotDevices } from '@/lib/services/studio/iot.service';

export default function IotLayout({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const isEditPage = pathname.includes('/edit');
  const [pendingCount, setPendingCount] = useState(0);

  useEffect(() => {
    let active = true;
    const refreshPendingCount = async () => {
      if (typeof document !== 'undefined' && document.hidden) return;
      try {
        const devices = await listIotDevices();
        if (active) setPendingCount(devices.filter((device) => !device.isApproved).length);
      } catch (error) {
        console.error('Failed to refresh pending IoT device count:', error);
      }
    };

    void refreshPendingCount();
    const interval = window.setInterval(() => void refreshPendingCount(), 30_000);
    const onVisibility = () => {
      if (!document.hidden) void refreshPendingCount();
    };
    window.addEventListener('focus', refreshPendingCount);
    document.addEventListener('visibilitychange', onVisibility);

    return () => {
      active = false;
      window.clearInterval(interval);
      window.removeEventListener('focus', refreshPendingCount);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, []);

  if (isEditPage) return <>{children}</>;

  const tabs = [
    { href: '/hardware/iot/devices', label: 'Perangkat disetujui', icon: Cpu },
    { href: '/hardware/iot/approval', label: 'Menunggu persetujuan', icon: CheckCircle2 },
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '20px' }}>
      <header style={{ display: 'flex', alignItems: 'center', gap: '14px' }}>
        <div style={{
          padding: '12px',
          borderRadius: '16px',
          backgroundColor: 'rgba(37, 99, 235, 0.12)',
          color: 'var(--primary-400)',
          border: '1px solid rgba(59, 130, 246, 0.25)',
          display: 'flex',
        }}>
          <Cpu size={24} />
        </div>
        <div>
          <h1 style={{ margin: 0, fontSize: '1.5rem', fontWeight: 800, color: 'var(--text-primary)' }}>Perangkat IoT</h1>
          <p style={{ margin: '2px 0 0', fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
            Kelola persetujuan perangkat dan konfigurasi tombol.
          </p>
        </div>
      </header>

      <nav
        aria-label="Navigasi perangkat IoT"
        className="iot-tabs"
      >
        {tabs.map((tab) => {
          const Icon = tab.icon;
          const active = pathname === tab.href || pathname.startsWith(`${tab.href}/`);
          return (
            <Link
              key={tab.href}
              href={tab.href}
              aria-current={active ? 'page' : undefined}
              className="iot-tab"
            >
              <Icon size={19} strokeWidth={2.2} />
              {tab.label}
              {tab.href === '/hardware/iot/approval' && pendingCount > 0 && (
                <span
                  aria-label={`${pendingCount} perangkat menunggu persetujuan`}
                  className="iot-tab-badge"
                >
                  {pendingCount > 99 ? '99+' : pendingCount}
                </span>
              )}
            </Link>
          );
        })}
      </nav>

      <div>{children}</div>
    </div>
  );
}
