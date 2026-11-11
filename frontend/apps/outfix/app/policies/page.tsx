export const metadata = { title: 'Rental policy — Outfix' };

export default function Policies() {
  return (
    <section className="section" style={{ maxWidth: 760 }}>
      <h1>Rental policy</h1>
      <h2>Rental windows</h2>
      <p className="muted">Standard rentals are 4 or 8 days. The window covers event day through return pickup; cleaning and QC time after pickup is on us.</p>
      <h2>Security deposit</h2>
      <p className="muted">A refundable deposit is held per item at booking (visible on every product). It is returned in full when the garment passes QC. Deductions apply only for documented damage, stains, missing accessories, or late returns.</p>
      <h2>Damage & late fees</h2>
      <p className="muted">Minor repairs (loose buttons, small tears) are deducted at actuals. Major damage may forfeit part or all of the deposit per the damage matrix agreed at booking. Late returns accrue a per-day fee shown at checkout.</p>
      <h2>Alterations</h2>
      <p className="muted">Minor fitting alterations (hemlines, blouse adjustments) can be requested at booking for an additional fee confirmed before dispatch. Structural changes are not permitted.</p>
      <h2>Hygiene</h2>
      <p className="muted">Every garment is professionally dry-cleaned and sanitised between rentals. Each unit has a single-owner rental cycle with QC inspection on return.</p>
      <h2>Cancellation & rescheduling</h2>
      <p className="muted">Orders can be cancelled free of charge until the dispatch stage. Rescheduling is subject to inventory availability and may attract a handling fee. Deposits on cancelled orders are released in full.</p>
      <h2>Care</h2>
      <p className="muted">Do not alter, dye or repair the garment yourself. Perfume and makeup contact should be minimized. Report any issue within 24 hours of delivery.</p>
      <p className="muted" style={{ marginTop: 30 }}>This is a demo specimen — the policy text is adapted from the Outfix rental agreement for illustration.</p>
    </section>
  );
}
