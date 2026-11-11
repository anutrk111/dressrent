'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminReview } from '../../../lib/api';
import { fmtDate } from '../../../lib/format';

export default function AdminReviews() {
  const [reviews, setReviews] = useState<AdminReview[]>([]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  async function load() { try { setReviews((await adminApi.reviews()).reviews); } catch (e) { setErr(e instanceof Error ? e.message : "load failed"); } }
  useEffect(() => { void load(); }, []);
  async function moderate(r: AdminReview, publish?: boolean) {
    try { await adminApi.moderateReview(r.id, publish); setMsg('Updated'); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }
  return (
    <>
      <div className="console-top"><h1>Reviews</h1><button className="chip" onClick={() => void load()}>Refresh</button></div>
      {err && <p className="error">{err}</p>}{msg && <p className="success">{msg}</p>}
      {reviews.map(r => (
        <div className="card" key={r.id} style={{ padding: '14px 18px', marginBottom: 10 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
            <div><strong>{'★'.repeat(r.rating)}{'☆'.repeat(5 - r.rating)}</strong> {r.title && <strong>— {r.title}</strong>}<br />
              <span className="muted">{r.outfit} · {r.occasion ?? ''} {r.fit ? `· fit: ${r.fit}` : ''} · {fmtDate(r.at)}</span></div>
            <span className={`status ${r.published ? '' : 'ghost'}`}>{r.published ? 'PUBLISHED' : 'PENDING'}</span>
          </div>
          {r.body && <p style={{ margin: '8px 0' }}>{r.body}</p>}
          {r.response && <p className="muted" style={{ fontSize: 12 }}>Response: {r.response}</p>}
          <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
            {!r.published
              ? <button className="btn sm" onClick={() => void moderate(r, true)}>Publish</button>
              : <button className="btn sm ghost" onClick={() => void moderate(r, false)}>Unpublish</button>}
            <button className="btn sm ghost" onClick={async () => {
              const resp = window.prompt('Admin response (shown publicly)?');
              if (resp !== null) { await adminApi.moderateReview(r.id, undefined, resp); await load(); }
            }}>Respond</button>
          </div>
        </div>
      ))}
      {reviews.length === 0 && <p className="muted">No reviews yet — customers can review after order completion.</p>}
    </>
  );
}
