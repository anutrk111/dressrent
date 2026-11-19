'use client';
import { fetchWahaQrPng, getWahaStatus, startWahaSession } from '@dressrent/api-client';
import { useCallback, useEffect, useRef, useState } from 'react';
import { WHATSAPP } from '../../../../lib/panel-sample';
import { BFF } from '../../../../lib/session';
import { Card, Notice, Panel, fieldClass } from '../../../../components/panel';

const POLL_MS = 3000;
const QR_REFRESH_MS = 30_000;

type LoadState = 'idle' | 'loading' | 'ready' | 'error';

function statusLabel(status: string): { text: string; className: string } {
  switch (status) {
    case 'WORKING':
      return { text: 'Connected', className: 'bg-emerald-100 text-emerald-900' };
    case 'SCAN_QR_CODE':
      return { text: 'Scan QR to connect', className: 'bg-amber-100 text-amber-950' };
    case 'UNREACHABLE':
      return { text: 'WAHA unreachable', className: 'bg-red-100 text-red-900' };
    default:
      return { text: status, className: 'bg-[#f7f3ec] text-[#1c1917]' };
  }
}

export default function WhatsAppSettings() {
  const [messages, setMessages] = useState(WHATSAPP.map(() => true));
  const [notice, setNotice] = useState('');
  const [session, setSession] = useState<string>('');
  const [connection, setConnection] = useState<string>('');
  const [loadState, setLoadState] = useState<LoadState>('loading');
  const [errorCode, setErrorCode] = useState('');
  const [qrUrl, setQrUrl] = useState<string | null>(null);
  const [pairingBusy, setPairingBusy] = useState(false);

  const qrUrlRef = useRef<string | null>(null);
  const qrInFlight = useRef(false);
  const mounted = useRef(true);
  const pollTimer = useRef<ReturnType<typeof setInterval> | null>(null);
  const qrRefreshTimer = useRef<ReturnType<typeof setInterval> | null>(null);
  const qrAbort = useRef<AbortController | null>(null);

  const clearQr = useCallback(() => {
    qrAbort.current?.abort();
    qrAbort.current = null;
    if (qrUrlRef.current) {
      URL.revokeObjectURL(qrUrlRef.current);
      qrUrlRef.current = null;
    }
    setQrUrl(null);
  }, []);

  const stopPolling = useCallback(() => {
    if (pollTimer.current) {
      clearInterval(pollTimer.current);
      pollTimer.current = null;
    }
    if (qrRefreshTimer.current) {
      clearInterval(qrRefreshTimer.current);
      qrRefreshTimer.current = null;
    }
  }, []);

  const setQrBlob = useCallback((blob: Blob) => {
    const next = URL.createObjectURL(blob);
    if (qrUrlRef.current) URL.revokeObjectURL(qrUrlRef.current);
    qrUrlRef.current = next;
    setQrUrl(next);
  }, []);

  const loadQr = useCallback(async () => {
    if (qrInFlight.current) return;
    qrInFlight.current = true;
    qrAbort.current?.abort();
    const ac = new AbortController();
    qrAbort.current = ac;
    try {
      const blob = await fetchWahaQrPng(BFF, ac.signal);
      if (!mounted.current) return;
      setQrBlob(blob);
      setErrorCode('');
    } catch (e) {
      if (!mounted.current || (e instanceof DOMException && e.name === 'AbortError')) return;
      const code = e instanceof Error ? e.message : 'REQUEST_FAILED';
      if (code !== 'WAHA_QR_NOT_AVAILABLE') setErrorCode(code);
    } finally {
      qrInFlight.current = false;
    }
  }, [setQrBlob]);

  const refreshStatus = useCallback(async () => {
    try {
      const body = await getWahaStatus(BFF, '');
      if (!mounted.current) return;
      setSession(body.session);
      setConnection(body.status);
      setLoadState('ready');
      setErrorCode('');
      if (body.status === 'WORKING') {
        stopPolling();
        clearQr();
      } else if (body.status === 'SCAN_QR_CODE') {
        void loadQr();
      } else {
        clearQr();
      }
      return body.status;
    } catch (e) {
      if (!mounted.current) return undefined;
      const code = e instanceof Error ? e.message : 'REQUEST_FAILED';
      setErrorCode(code);
      setLoadState('error');
      clearQr();
      stopPolling();
      return undefined;
    }
  }, [clearQr, loadQr, stopPolling]);

  const startPairing = useCallback(async () => {
    setPairingBusy(true);
    setNotice('');
    try {
      const body = await startWahaSession(BFF, '');
      if (!mounted.current) return;
      setSession(body.session);
      setConnection(body.status);
      setLoadState('ready');
      if (body.status === 'WORKING') {
        setNotice('Session is already connected. No pairing needed.');
        clearQr();
        stopPolling();
      } else {
        setNotice('Pairing started. Scan the QR with WhatsApp → Linked devices.');
        await refreshStatus();
      }
    } catch (e) {
      const code = e instanceof Error ? e.message : 'REQUEST_FAILED';
      setErrorCode(code);
      setNotice('');
    } finally {
      setPairingBusy(false);
    }
  }, [clearQr, refreshStatus, stopPolling]);

  useEffect(() => {
    mounted.current = true;
    void refreshStatus();
    return () => {
      mounted.current = false;
      stopPolling();
      clearQr();
    };
  }, [clearQr, refreshStatus, stopPolling]);

  useEffect(() => {
    stopPolling();
    if (connection === 'WORKING' || !connection) return;
    pollTimer.current = setInterval(() => void refreshStatus(), POLL_MS);
    if (connection === 'SCAN_QR_CODE') {
      qrRefreshTimer.current = setInterval(() => void loadQr(), QR_REFRESH_MS);
    }
    return () => {
      stopPolling();
    };
  }, [connection, loadQr, refreshStatus, stopPolling]);

  const badge = statusLabel(connection || (loadState === 'loading' ? 'Loading…' : '—'));

  return (
    <Panel>
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-xs text-[#8d867e]">Outbound WhatsApp · garment handover & notices</p>
          <h1 className="mt-2 text-[32px] leading-none font-semibold tracking-tight">WhatsApp setting</h1>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            disabled={pairingBusy}
            onClick={() => void startPairing()}
            className="rounded-xl bg-[#8d234c] px-3.5 py-2 text-sm font-medium text-white disabled:opacity-60"
          >
            {pairingBusy ? 'Starting…' : 'Start / refresh pairing'}
          </button>
          <button
            type="button"
            onClick={() => void refreshStatus()}
            className="rounded-xl border border-[#e6dfd4] bg-white px-3.5 py-2 text-sm font-medium text-[#1c1917]"
          >
            Refresh status
          </button>
        </div>
      </div>
      {notice ? <Notice>{notice}</Notice> : null}
      {errorCode ? (
        <Notice>
          {errorCode === 'WAHA_NOT_CONFIGURED'
            ? 'WAHA is not configured on the API host. Set WAHA_BASE_URL and the server-side WAHA credentials env vars, then restart the API.'
            : errorCode === 'UNAUTHENTICATED' || errorCode === 'FORBIDDEN'
              ? 'You need admin access with integrations.manage to manage WhatsApp pairing.'
              : `Could not reach WAHA (${errorCode}). Check that the container is running on the server.`}
        </Notice>
      ) : null}

      <div className="grid gap-3 lg:grid-cols-2">
        <Card className="lg:row-span-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="font-semibold">WAHA session</h2>
            <span className={`rounded-full px-3 py-1 text-xs font-medium ${badge.className}`}>{badge.text}</span>
          </div>
          <dl className="mt-3 grid gap-2 text-sm">
            <InfoRow label="Session name" value={session || '—'} />
            <InfoRow label="Connection state" value={connection || '—'} />
            <InfoRow label="Dashboard" value="Server localhost only (not exposed)" />
            <InfoRow label="Health" value={connection === 'WORKING' ? 'Ready to send' : connection === 'SCAN_QR_CODE' ? 'Awaiting phone scan' : 'Check pairing'} />
          </dl>
          {connection === 'SCAN_QR_CODE' ? (
            <div className="mt-4 flex flex-col items-center gap-3">
              <p className="text-center text-sm text-[#6f6862]">
                Open WhatsApp on your phone → <b>Linked devices</b> → <b>Link a device</b>, then scan this QR.
              </p>
              {qrUrl ? (
                // eslint-disable-next-line @next/next/no-img-element -- blob URL from authenticated BFF
                <img
                  src={qrUrl}
                  alt="WhatsApp pairing QR code"
                  className="max-w-[min(100%,280px)] rounded-xl border border-[#e6dfd4] bg-white p-3 shadow-sm"
                />
              ) : (
                <p className="text-sm text-[#8d867e]">Loading QR…</p>
              )}
              <button
                type="button"
                className="text-xs font-medium text-[#8d234c] hover:underline"
                onClick={() => void loadQr()}
              >
                Reload QR
              </button>
            </div>
          ) : connection === 'WORKING' ? (
            <p className="mt-4 text-sm text-[#6f6862]">
              WhatsApp is linked. Outbound messages use this session. To use another phone, unlink from WAHA on the server first — this screen does not log out or reset sessions automatically.
            </p>
          ) : (
            <p className="mt-4 text-xs leading-5 text-[#6f6862]">
              Press <b>Start / refresh pairing</b> when WAHA is running. QR appears when the session is in scan mode.
            </p>
          )}
        </Card>

        <Card>
          <h2 className="font-semibold">Transfer handover OTP</h2>
          <p className="mt-2 text-sm text-[#6f6862]">
            Garment transfer codes via WhatsApp are controlled by <code className="text-xs">WAHA_TRANSFER_OTP</code> on the API host — not from this screen.
          </p>
          <label className="mt-4 grid gap-1 text-xs text-[#6f6862]">
            Send pacing (server env)
            <input className={fieldClass} defaultValue="5000–7000 ms between attempts" readOnly aria-readonly />
          </label>
          <p className="mt-2 text-xs text-[#8d867e]">Customer login OTP stays on the SMS OTP adapter, not WAHA.</p>
        </Card>

        <Card className="lg:col-span-2">
          <h2 className="font-semibold">Message templates</h2>
          <p className="mt-1 text-xs text-[#6f6862]">Sample toggles — live template routing is not wired here yet.</p>
          <ul className="mt-3 grid gap-3 text-sm sm:grid-cols-2">
            {WHATSAPP.map((label, index) => (
              <li key={label} className="flex items-center justify-between gap-3 rounded-xl bg-[#f7f3ec] px-3 py-2.5">
                <span className="min-w-0">{label}</span>
                <button
                  type="button"
                  role="switch"
                  aria-checked={messages[index] ?? false}
                  aria-label={label}
                  onClick={() => setMessages((current) => current.map((item, i) => (i === index ? !item : item)))}
                  className={`relative h-6 w-11 shrink-0 rounded-full ${messages[index] ? 'bg-[#8d234c]' : 'bg-[#e6dfd4]'}`}
                >
                  <span className={`absolute top-0.5 size-5 rounded-full bg-white transition-all ${messages[index] ? 'left-5' : 'left-0.5'}`} />
                </button>
              </li>
            ))}
          </ul>
        </Card>
      </div>
    </Panel>
  );
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-3 rounded-xl bg-[#f7f3ec] px-3 py-2">
      <dt className="text-[#6f6862]">{label}</dt>
      <dd className="text-right font-medium">{value}</dd>
    </div>
  );
}