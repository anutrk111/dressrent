export const metadata = { title: 'How it works — Outfix' };

export default function HowItWorks() {
  return (
    <section className="section" style={{ maxWidth: 760 }}>
      <h1>How renting works</h1>
      <div className="steps" style={{ marginTop: 24 }}>
        <div className="step"><h3>Pick your event date</h3><p>Choose a 4 or 8 day rental window. Delivery is scheduled 1–2 days before your event; pickup 1 day after it ends.</p></div>
        <div className="step"><h3>We prep & deliver</h3><p>Each piece is dry-cleaned, QC-checked and tailored to your measurements before dispatch.</p></div>
        <div className="step"><h3>Wear it</h3><p>Enjoy designer fashion at a fraction of retail price. Track your order at any time.</p></div>
        <div className="step"><h3>Return & refund</h3><p>We collect the outfit, inspect it, and refund your security deposit minus documented damage or late fees.</p></div>
      </div>
      <h2 style={{ marginTop: 40 }}>Cities</h2>
      <p className="muted">Currently delivering in New Delhi, Gurgaon, Noida, Ghaziabad and Faridabad.</p>
    </section>
  );
}
