export default function NotFound() {
  return (
    <section className="section" style={{ textAlign: 'center', padding: '80px 20px' }}>
      <h1 style={{ fontSize: 48, marginBottom: 8 }}>404</h1>
      <p className="muted">This page has been returned — just like a late rental.</p>
      <a href="/" className="btn" style={{ display: 'inline-block', marginTop: 18 }}>Back to homepage</a>
    </section>
  );
}
