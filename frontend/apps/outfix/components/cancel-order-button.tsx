'use client';
import { useState } from 'react';
import { useRouter } from 'next/navigation';
import { api } from '../lib/api';

export default function CancelOrderButton({ id, status }: { id: string; status: string }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  if (status !== 'CONFIRMED') return null;
  return (
    <span>
      <button className="btn sm ghost" disabled={busy} onClick={async () => {
        if (!window.confirm('Cancel this order? Refund of the security deposit will be queued.')) return;
        setBusy(true); setErr('');
        try { await api.cancelMyOrder(id); router.refresh(); }
        catch (e) { setErr(e instanceof Error ? e.message : 'cancel failed'); }
        finally { setBusy(false); }
      }}>{busy ? 'Cancelling…' : 'Cancel order'}</button>
      {err && <span className="error" style={{ marginLeft: 8, fontSize: 12 }}>{err}</span>}
    </span>
  );
}
