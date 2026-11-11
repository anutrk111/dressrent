import { api } from '../lib/api';
import { fmtDate } from '../lib/format';

export default async function ReviewsSection({ slug }: { slug: string }) {
  let data;
  try { data = await api.productReviews(slug); } catch { return null; }
  if (!data.count) return null;
  return (
    <section style={{ marginTop: 40 }}>
      <h2>Reviews <span className="muted" style={{ fontSize: 16 }}>({data.count} · {'★'.repeat(Math.round(data.avg_rating ?? 0))})</span></h2>
      {data.reviews.slice(0, 10).map((r, i) => (
        <div key={i} className="card" style={{ padding: '12px 16px', marginBottom: 10 }}>
          <strong>{'★'.repeat(r.rating)}{'☆'.repeat(5 - r.rating)}</strong>
          {r.title && <strong> — {r.title}</strong>}
          <div className="muted" style={{ fontSize: 12 }}>{r.occasion ?? ''}{r.fit ? ` · fit: ${r.fit}` : ''} · {fmtDate(r.at)}</div>
          {r.body && <p style={{ margin: '6px 0 0' }}>{r.body}</p>}
        </div>
      ))}
    </section>
  );
}
