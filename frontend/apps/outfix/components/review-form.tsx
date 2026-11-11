'use client';
import { useState } from 'react';
import { api } from '../lib/api';

export default function ReviewForm({ orderId, phone, outfitName }: { orderId: string; phone: string; outfitName?: string }) {
  const [open, setOpen] = useState(false);
  const [rating, setRating] = useState(5);
  const [title, setTitle] = useState('');
  const [body, setBody] = useState('');
  const [fit, setFit] = useState('');
  const [msg, setMsg] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  if (!open) return <button className="btn sm" onClick={() => setOpen(true)}>Write a review</button>;
  return (
    <div className="card" style={{ padding: 16, maxWidth: 480 }}>
      <h3 style={{ marginTop: 0 }}>Review {outfitName ?? 'your rental'}</h3>
      <label>Rating
        <select value={rating} onChange={e => setRating(Number(e.target.value))}>
          {[5,4,3,2,1].map(n => <option key={n} value={n}>{'★'.repeat(n)}{'☆'.repeat(5-n)}</option>)}
        </select>
      </label>
      <label>Title<input value={title} onChange={e => setTitle(e.target.value)} placeholder="Fit, fabric, styling…" /></label>
      <label>Review<textarea rows={3} value={body} onChange={e => setBody(e.target.value)} /></label>
      <label>Fit feedback
        <select value={fit} onChange={e => setFit(e.target.value)}>
          <option value="">—</option><option value="TRUE_TO_SIZE">True to size</option>
          <option value="RUNS_SMALL">Runs small</option><option value="RUNS_LARGE">Runs large</option>
        </select>
      </label>
      {err && <p className="error">{err}</p>}
      {msg && <p className="success">{msg}</p>}
      <button className="btn sm" disabled={busy || !body.trim()} onClick={async () => {
        setBusy(true); setErr('');
        try {
          const r = await api.submitReview({ order_id: orderId, phone, rating, title: title || undefined, body, fit: fit || undefined });
          setMsg(`Thanks! Review submitted (${r.status}).`); setOpen(false);
        } catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
        finally { setBusy(false); }
      }}>{busy ? 'Submitting…' : 'Submit review'}</button>
    </div>
  );
}
