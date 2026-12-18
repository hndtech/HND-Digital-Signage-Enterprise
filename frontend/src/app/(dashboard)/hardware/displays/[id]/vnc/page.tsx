'use client';

import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  CircleDot,
  CornerDownLeft,
  Home,
  Layers,
  MonitorSmartphone,
  Play,
  Square,
  WifiOff,
} from 'lucide-react';
import { useDisplayDetail } from '../context/DisplayDetailContext';
import { pushDeviceCommand, ServerCommandType } from '@/lib/services/hardware/device.service';
import { useCan } from '@/lib/permissions';

const COMMAND_VNC_CONTROL = 7 as ServerCommandType;

const VNC_QUALITY_PRESETS = {
  low: { label: 'Hemat (10 FPS)', fps: 10, maxWidth: 640, quality: 55 },
  balanced: { label: 'Seimbang (15 FPS)', fps: 15, maxWidth: 800, quality: 65 },
  smooth: { label: 'Halus HD (24 FPS)', fps: 24, maxWidth: 960, quality: 75 },
} as const;

type VncQualityKey = keyof typeof VNC_QUALITY_PRESETS;

type VncFrame = {
  timestampMs?: number;
  width?: number;
  height?: number;
  jpegData?: string;
};

export default function DisplayVncPage() {
  const { device, deviceId, isLiveConnected } = useDisplayDetail();
  const canControl = useCan(['can_manage_distribution']);

  const [sessionActive, setSessionActive] = useState(false);
  const [qualityKey, setQualityKey] = useState<VncQualityKey>('balanced');
  const [frame, setFrame] = useState<VncFrame | null>(null);
  const [fpsCount, setFpsCount] = useState(0);
  const [statusMsg, setStatusMsg] = useState('Sesi VNC belum aktif');
  const [sendingKey, setSendingKey] = useState<string | null>(null);

  const imgRef = useRef<HTMLImageElement | null>(null);
  const dragStartRef = useRef<{ x: number; y: number } | null>(null);
  const frameTicksRef = useRef<number[]>([]);

  const sendVncPayload = useCallback(
    async (payload: Record<string, any>) => {
      if (!deviceId || !canControl) return;
      try {
        await pushDeviceCommand(deviceId, COMMAND_VNC_CONTROL, JSON.stringify(payload));
      } catch (err: any) {
        setStatusMsg(err?.message || 'Gagal mengirim perintah VNC');
      }
    },
    [deviceId, canControl]
  );

  const startSession = useCallback(
    async (presetKey: VncQualityKey = qualityKey) => {
      const preset = VNC_QUALITY_PRESETS[presetKey];
      setSessionActive(true);
      setStatusMsg('Menghubungkan ke layar player...');
      await sendVncPayload({
        action: 'start',
        fps: preset.fps,
        maxWidth: preset.maxWidth,
        quality: preset.quality,
      });
    },
    [qualityKey, sendVncPayload]
  );

  const handleQualityChange = async (nextKey: VncQualityKey) => {
    setQualityKey(nextKey);
    if (sessionActive) {
      const preset = VNC_QUALITY_PRESETS[nextKey];
      await sendVncPayload({
        action: 'start',
        fps: preset.fps,
        maxWidth: preset.maxWidth,
        quality: preset.quality,
      });
    }
  };

  const stopSession = useCallback(async () => {
    setSessionActive(false);
    setStatusMsg('Sesi VNC dihentikan');
    await sendVncPayload({ action: 'stop' });
  }, [sendVncPayload]);

  useEffect(() => {
    if (!sessionActive || !deviceId) return;

    let active = true;
    const controller = new AbortController();

    const getToken = () => {
      try {
        return JSON.parse(localStorage.getItem('dkasigma_session') || '{}').token || '';
      } catch {
        return '';
      }
    };

    const readStream = async () => {
      while (active) {
        try {
          const token = getToken();
          const response = await fetch(
            `/api/grpc/distribution/stream/WatchDeviceDiagnostics?deviceId=${encodeURIComponent(deviceId)}`,
            {
              headers: token ? { authorization: `Bearer ${token}` } : {},
              signal: controller.signal,
            }
          );
          if (!response.ok || !response.body) {
            throw new Error(`HTTP ${response.status}`);
          }
          setStatusMsg('Menunggu frame layar dari player...');
          const reader = response.body.getReader();
          const decoder = new TextDecoder();
          let buffer = '';

          while (active) {
            const { done, value } = await reader.read();
            buffer += decoder.decode(value, { stream: !done });
            const blocks = buffer.split('\n\n');
            buffer = blocks.pop() || '';
            for (const block of blocks) {
              const dataLine = block
                .split('\n')
                .find((line) => line.startsWith('data: '));
              if (!dataLine) continue;
              try {
                const parsed = JSON.parse(dataLine.slice(6));
                if (parsed?.vncFrame?.jpegData) {
                  setFrame(parsed.vncFrame);
                  setStatusMsg('Terhubung • Live');
                  const now = Date.now();
                  frameTicksRef.current = [...frameTicksRef.current.filter((t) => now - t < 1000), now];
                  setFpsCount(frameTicksRef.current.length);
                }
              } catch {
                // Ignore malformed chunk
              }
            }
            if (done) break;
          }
        } catch (err: any) {
          if (!active || err?.name === 'AbortError') break;
          setStatusMsg(`Menunggu stream (${err?.message || 'reconnecting'})...`);
          await new Promise((r) => setTimeout(r, 1500));
        }
      }
    };

    void readStream();

    return () => {
      active = false;
      controller.abort();
      void sendVncPayload({ action: 'stop' });
    };
  }, [sessionActive, deviceId, sendVncPayload]);

  const getNormalizedCoords = (e: React.PointerEvent<HTMLImageElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const y = Math.min(1, Math.max(0, (e.clientY - rect.top) / Math.max(1, rect.height)));
    return { x: Number(x.toFixed(4)), y: Number(y.toFixed(4)) };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLImageElement>) => {
    if (!sessionActive || !canControl) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragStartRef.current = getNormalizedCoords(e);
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLImageElement>) => {
    if (!sessionActive || !canControl || !dragStartRef.current) return;
    const end = getNormalizedCoords(e);
    const start = dragStartRef.current;
    dragStartRef.current = null;

    const dx = Math.abs(end.x - start.x);
    const dy = Math.abs(end.y - start.y);
    if (dx > 0.025 || dy > 0.025) {
      void sendVncPayload({
        action: 'swipe',
        x1: start.x,
        y1: start.y,
        x2: end.x,
        y2: end.y,
        durationMs: 240,
      });
    } else {
      void sendVncPayload({ action: 'tap', x: end.x, y: end.y });
    }
  };

  const frameW = frame?.width || device?.screenWidth || 16;
  const frameH = frame?.height || device?.screenHeight || 9;
  const isPortraitFrame = frameH > frameW;

  const handleKey = async (key: string) => {
    if (!canControl) return;
    setSendingKey(key);
    await sendVncPayload({ action: 'key', key });
    setTimeout(() => setSendingKey((prev) => (prev === key ? null : prev)), 180);
  };

  if (!canControl) {
    return (
      <div className="card-elevated" style={{ padding: 24, color: 'var(--text-secondary)', fontSize: '0.875rem' }}>
        Anda tidak memiliki izin <code>can_manage_distribution</code> untuk mengendalikan layar jarak jauh.
      </div>
    );
  }

  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) 260px', gap: 16, alignItems: 'start' }}>
      {/* Live Screen Canvas */}
      <div
        className="card-elevated"
        style={{
          padding: 16,
          display: 'flex',
          flexDirection: 'column',
          gap: 12,
          backgroundColor: 'var(--bg-surface)',
          border: '1px solid var(--border-subtle)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <MonitorSmartphone size={18} color="var(--primary-600)" />
            <span style={{ fontWeight: 700, fontSize: '0.9375rem', color: 'var(--text-primary)' }}>
              Embedded VNC Viewer
            </span>
            <span style={{ fontSize: '0.72rem', color: 'var(--text-muted)', fontWeight: 600 }}>
              {isPortraitFrame ? 'Portrait' : 'Landscape'} {frame?.width && frame?.height ? `(${frame.width}×${frame.height})` : ''}
            </span>
            <span style={{ fontSize: '0.75rem', color: sessionActive ? 'var(--accent-emerald)' : 'var(--text-muted)', fontWeight: 600 }}>
              {statusMsg} {sessionActive && fpsCount > 0 ? `(${fpsCount} FPS)` : ''}
            </span>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <select
              value={qualityKey}
              onChange={(e) => void handleQualityChange(e.target.value as VncQualityKey)}
              aria-label="Kualitas stream VNC"
              style={{
                height: 34,
                padding: '0 10px',
                fontSize: '0.78rem',
                fontWeight: 600,
                borderRadius: 8,
                backgroundColor: 'var(--bg-surface-elevated)',
                border: '1px solid var(--border-subtle)',
                color: 'var(--text-primary)',
                cursor: 'pointer',
              }}
            >
              {Object.entries(VNC_QUALITY_PRESETS).map(([key, p]) => (
                <option key={key} value={key}>
                  {p.label}
                </option>
              ))}
            </select>

            {!sessionActive ? (
              <button
                type="button"
                className="btn btn-primary"
                disabled={!isLiveConnected}
                onClick={() => void startSession()}
                style={{ padding: '7px 14px' }}
              >
                <Play size={14} />
                <span>Mulai Remote VNC</span>
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-danger"
                onClick={stopSession}
                style={{ padding: '7px 14px', color: 'var(--accent-rose)' }}
              >
                <Square size={14} />
                <span>Hentikan Sesi</span>
              </button>
            )}
          </div>
        </div>

        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: '12px 0',
            width: '100%',
          }}
        >
          <div
            style={{
              position: 'relative',
              aspectRatio: `${frameW} / ${frameH}`,
              width: isPortraitFrame ? 'auto' : '100%',
              height: isPortraitFrame ? 'min(72vh, 640px)' : 'auto',
              maxWidth: '100%',
              maxHeight: '72vh',
              backgroundColor: '#090d16',
              borderRadius: 16,
              border: '3px solid var(--border-strong)',
              boxShadow: '0 14px 36px rgba(0, 0, 0, 0.25)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              overflow: 'hidden',
            }}
          >
            {!isLiveConnected ? (
              <div style={{ textAlign: 'center', color: 'var(--text-muted)', padding: 24 }}>
                <WifiOff size={32} style={{ margin: '0 auto 10px', opacity: 0.6 }} />
                <div style={{ fontSize: '0.875rem', fontWeight: 600 }}>Player sedang offline</div>
              </div>
            ) : frame?.jpegData ? (
              <img
                ref={imgRef}
                src={`data:image/jpeg;base64,${frame.jpegData}`}
                alt="Live Player Screen"
                draggable={false}
                onPointerDown={handlePointerDown}
                onPointerUp={handlePointerUp}
                style={{
                  width: '100%',
                  height: '100%',
                  objectFit: 'contain',
                  cursor: sessionActive ? 'crosshair' : 'default',
                  userSelect: 'none',
                  touchAction: 'none',
                }}
              />
            ) : (
              <div style={{ textAlign: 'center', color: '#94a3b8', padding: 24, fontSize: '0.8125rem' }}>
                {sessionActive
                  ? 'Menunggu frame layar pertama dari Android Player...'
                  : 'Klik "Mulai Remote VNC" untuk melihat layar TV secara live dan mengirim klik/swipe.'}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Virtual TV Remote Control */}
      <div
        className="card-elevated"
        style={{
          padding: 16,
          display: 'flex',
          flexDirection: 'column',
          gap: 14,
          backgroundColor: 'var(--bg-surface)',
          border: '1px solid var(--border-subtle)',
        }}
      >
        <div style={{ fontSize: '0.75rem', fontWeight: 700, color: 'var(--text-secondary)', textTransform: 'uppercase' }}>
          Remote D-Pad TV
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 8 }}>
          <div />
          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('DPAD_UP')}
            style={{ padding: 10, opacity: sendingKey === 'DPAD_UP' ? 0.6 : 1 }}
            title="Atas"
          >
            <ArrowUp size={16} />
          </button>
          <div />

          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('DPAD_LEFT')}
            style={{ padding: 10, opacity: sendingKey === 'DPAD_LEFT' ? 0.6 : 1 }}
            title="Kiri"
          >
            <ArrowLeft size={16} />
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={!isLiveConnected}
            onClick={() => handleKey('DPAD_CENTER')}
            style={{ padding: 10, opacity: sendingKey === 'DPAD_CENTER' ? 0.7 : 1 }}
            title="OK / Enter"
          >
            <CircleDot size={16} />
          </button>
          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('DPAD_RIGHT')}
            style={{ padding: 10, opacity: sendingKey === 'DPAD_RIGHT' ? 0.6 : 1 }}
            title="Kanan"
          >
            <ArrowRight size={16} />
          </button>

          <div />
          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('DPAD_DOWN')}
            style={{ padding: 10, opacity: sendingKey === 'DPAD_DOWN' ? 0.6 : 1 }}
            title="Bawah"
          >
            <ArrowDown size={16} />
          </button>
          <div />
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 8, paddingTop: 8, borderTop: '1px solid var(--border-subtle)' }}>
          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('BACK')}
            style={{ padding: '8px 4px', fontSize: '0.72rem' }}
            title="Back"
          >
            <CornerDownLeft size={14} />
            <span>Back</span>
          </button>
          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('HOME')}
            style={{ padding: '8px 4px', fontSize: '0.72rem' }}
            title="Home"
          >
            <Home size={14} />
            <span>Home</span>
          </button>
          <button
            type="button"
            className="btn btn-outline"
            disabled={!isLiveConnected}
            onClick={() => handleKey('RECENTS')}
            style={{ padding: '8px 4px', fontSize: '0.72rem' }}
            title="Recents"
          >
            <Layers size={14} />
            <span>Apps</span>
          </button>
        </div>

        <button
          type="button"
          className="btn btn-outline"
          disabled={!isLiveConnected}
          onClick={() =>
            void sendVncPayload({
              action: 'swipe',
              x1: 0.02,
              y1: 0.5,
              x2: 0.45,
              y2: 0.5,
              durationMs: 220,
            })
          }
          style={{ width: '100%', padding: '8px 10px', fontSize: '0.75rem' }}
          title="Kirim gesture Swipe Back dari tepi kiri"
        >
          <ArrowLeft size={14} />
          <span>Swipe Back (Gesture)</span>
        </button>

        <div style={{ fontSize: '0.72rem', color: 'var(--text-muted)', lineHeight: 1.45 }}>
          Klik langsung pada layar untuk tap, atau tahan &amp; geser untuk swipe. Navigasi sistem penuh membutuhkan layanan aksesibilitas aktif di TV.
        </div>
      </div>
    </div>
  );
}
