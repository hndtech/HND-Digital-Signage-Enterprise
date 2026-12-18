import { getActiveImpersonationId } from '@/context/ImpersonationContext';

export async function invokeApi<T>(endpoint: string, payload: any, timeoutMs = 20000): Promise<T> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (typeof window !== 'undefined') {
    try {
      const raw = localStorage.getItem('dkasigma_session');
      if (raw) {
        const session = JSON.parse(raw);
        if (session && session.token) headers['authorization'] = `Bearer ${session.token}`;
      }
      const impersonatedCorpId = getActiveImpersonationId();
      if (impersonatedCorpId) {
        headers['x-corporation-id'] = impersonatedCorpId;
      }
    } catch {}
  }

  const controller = new AbortController();
  const timeoutId = setTimeout(() => controller.abort(), timeoutMs);

  try {
    const res = await fetch(endpoint, {
      method: 'POST',
      headers,
      body: JSON.stringify(payload),
      signal: controller.signal,
    });

    if (!res.ok) {
      const errorData = await res.json().catch(() => ({}));
      throw new Error(errorData.error || `HTTP Error ${res.status}`);
    }
    return res.json();
  } catch (err: any) {
    if (err?.name === 'AbortError') {
      throw new Error('Permintaan ke server melebihi batas waktu. Silakan coba lagi.');
    }
    throw err;
  } finally {
    clearTimeout(timeoutId);
  }
}
