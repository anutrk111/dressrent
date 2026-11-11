'use client';

export default function Error({ reset }: { error: Error; reset: () => void }) {
  return (
    <section className="section" style={{ textAlign: 'center', padding: '80px 20px' }}>
      <h1 style={{ fontSize: 32 }}>Something went wrong</h1>
      <p className="muted">The page hit a snag. Try again or head back home.</p>
      <button className="btn" style={{ marginTop: 18 }} onClick={reset}>Try again</button>{' '}
      <a href="/" className="btn ghost" style={{ display: 'inline-block' }}>Home</a>
    </section>
  );
}
