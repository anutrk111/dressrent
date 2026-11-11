'use client';
import { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import {
  getMe,
  createSlotTemplate,
  financeReconciliation,
  getBookingPolicy,
  listOpsReviews,
  reconcileRefund,
  reservePayout,
  resolveOpsReview,
  setPincode,
  setSlotCapacity,
  setSlotTemplateActive,
  updateBookingPolicy,
  assignTask,
} from '@dressrent/api-client';
import type { BookingPolicy, OpsReview, ReconRow } from '@dressrent/api-client';
import { BFF, day, paise, signOut } from '../../lib/session';

const TABS = ['Operations', 'Policy', 'Serviceability', 'Slots', 'Finance', 'Dispatch'] as const;
type Tab = (typeof TABS)[number];
const field = { display: 'grid', gap: 4, marginBottom: 10 } as const;
const btn = { marginRight: 8 } as const;

export default function Dashboard() {
  const [signedIn, setSignedIn] = useState<boolean | null>(null);
  const [tab, setTab] = useState<Tab>('Operations');
  const [error, setError] = useState('');
  const [note, setNote] = useState('');

  function run(fn: () => Promise<void>) {
    setError(''); setNote('');
    return fn().catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }

  useEffect(() => {
    void getMe(BFF, '')
      .then((m) => setSignedIn(m.is_admin || m.permissions.length > 0))
      .catch(() => setSignedIn(false));
  }, []);
  if (signedIn === null) return <main style={{ padding: 24 }}><p>Loading…</p></main>;
  if (!signedIn) {
    return (
      <main style={{ padding: 24 }}>
        <h1>Operations workspace</h1>
        <p><Link href="/login">Sign in</Link> with an admin account to continue.</p>
      </main>
    );
  }
  return (
    <main style={{ padding: 24, maxWidth: 860, margin: '0 auto' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between' }}>
        <h1>Operations workspace</h1>
        <button onClick={() => void signOut().then(() => location.reload())}>Sign out</button>
      </div>
      <nav style={{ display: 'flex', gap: 8, marginBottom: 20, flexWrap: 'wrap' }}>
        {TABS.map((t) => (
          <button key={t} onClick={() => setTab(t)} style={{ fontWeight: tab === t ? 700 : 400 }}>{t}</button>
        ))}
      </nav>
      {tab === 'Operations' ? <OpsTab run={run} setNote={setNote} /> : null}
      {tab === 'Policy' ? <PolicyTab run={run} setNote={setNote} /> : null}
      {tab === 'Serviceability' ? <PinsTab run={run} setNote={setNote} /> : null}
      {tab === 'Slots' ? <SlotsTab run={run} setNote={setNote} /> : null}
      {tab === 'Finance' ? <FinanceTab run={run} setNote={setNote} /> : null}
      {tab === 'Dispatch' ? <DispatchTab run={run} setNote={setNote} /> : null}
      {error ? <p role="alert">Error: {error}</p> : null}
      {note ? <p>{note}</p> : null}
    </main>
  );
}

function OpsTab({ run, setNote }: { run: (f: () => Promise<void>) => Promise<void>; setNote: (s: string) => void }) {
  const token = '';
  const [reviews, setReviews] = useState<OpsReview[] | null>(null);
  const load = useCallback(() => run(async () => setReviews((await listOpsReviews(BFF, token, true)).reviews)), [run, token]);
  useEffect(() => { void load(); }, [load]);
  if (!reviews) return <p>Loading…</p>;
  if (!reviews.length) return <p>No open operational reviews.</p>;
  return (
    <section>
      <h2>Open reviews ({reviews.length})</h2>
      <ul style={{ padding: 0, listStyle: 'none', display: 'grid', gap: 8 }}>
        {reviews.map((r) => (
          <li key={r.id} style={{ border: '1px solid #ccc', padding: 10 }}>
            <b>{r.kind}</b> — {r.reason}
            <div><small>{day(r.created_at)} · {r.subject_id}</small></div>
            <button style={btn} onClick={() => void run(async () => { await resolveOpsReview(BFF, token, r.id); setNote('Resolved'); await load(); })}>Resolve</button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function PolicyTab({ run, setNote }: { run: (f: () => Promise<void>) => Promise<void>; setNote: (s: string) => void }) {
  const token = '';
  const [p, setP] = useState<BookingPolicy | null>(null);
  const [form, setForm] = useState<Record<string, string>>({});
  const [decision, setDecision] = useState('');
  useEffect(() => {
    void run(async () => {
      const r = await getBookingPolicy(BFF, token);
      setP(r.policy);
      setForm({
        hold_secs: String(r.policy.hold_secs),
        horizon_days: String(r.policy.horizon_days),
        min_lead_minutes: String(r.policy.min_lead_minutes),
        max_rental_days: r.policy.max_rental_days == null ? '' : String(r.policy.max_rental_days),
      });
    });
  }, [run, token]);
  if (!p) return <p>Loading…</p>;
  const num = (k: string) => (form[k] === '' ? undefined : Number(form[k]));
  return (
    <section>
      <h2>Booking policy <small>rev {p.revision}{p.provisional ? ' · PROVISIONAL' : ''}</small></h2>
      {p.provisional ? <p>Values are provisional until a business decision is confirmed (O-01..O-13 PROPOSED).</p> : null}
      {(['hold_secs', 'horizon_days', 'min_lead_minutes', 'max_rental_days'] as const).map((k) => (
        <label key={k} style={field}>{k}
          <input value={form[k] ?? ''} onChange={(e) => setForm({ ...form, [k]: e.target.value })} inputMode="numeric" />
        </label>
      ))}
      <label style={field}>Confirm decision id (clears provisional — requires CONFIRMED record)
        <input value={decision} onChange={(e) => setDecision(e.target.value)} placeholder="O-xx or blank" />
      </label>
      <button onClick={() => void run(async () => {
        const r = await updateBookingPolicy(BFF, token, {
          hold_secs: num('hold_secs'), horizon_days: num('horizon_days'),
          min_lead_minutes: num('min_lead_minutes'),
          max_rental_days: form.max_rental_days === '' ? null : Number(form.max_rental_days),
          ...(decision ? { confirm_decision_id: decision } : {}),
        });
        setP(r.policy); setNote(`Policy updated to revision ${r.policy.revision}`);
      })}>Save new revision</button>
    </section>
  );
}

function PinsTab({ run, setNote }: { run: (f: () => Promise<void>) => Promise<void>; setNote: (s: string) => void }) {
  const token = '';
  const [pin, setPin] = useState('');
  const [city, setCity] = useState('');
  return (
    <section>
      <h2>Serviceable pincodes</h2>
      <label style={field}>Pincode<input value={pin} onChange={(e) => setPin(e.target.value)} inputMode="numeric" /></label>
      <label style={field}>City id (required to onboard a new pincode)<input value={city} onChange={(e) => setCity(e.target.value)} /></label>
      <button style={btn} disabled={!pin} onClick={() => void run(async () => {
        await setPincode(BFF, token, pin, true, city || undefined);
        setNote(`Pincode ${pin} activated`);
      })}>Activate</button>
      <button disabled={!pin} onClick={() => void run(async () => {
        const r = await setPincode(BFF, token, pin, false);
        setNote(`Pincode ${pin} deactivated — ${r.flagged_commitments} commitment(s) flagged for review`);
      })}>Deactivate (flags open commitments)</button>
    </section>
  );
}

function SlotsTab({ run, setNote }: { run: (f: () => Promise<void>) => Promise<void>; setNote: (s: string) => void }) {
  const token = '';
  const [slot, setSlot] = useState(''); const [cap, setCap] = useState('');
  const [tmpl, setTmpl] = useState(''); const [city, setCity] = useState('');
  const [kind, setKind] = useState<'DELIVERY' | 'PICKUP'>('DELIVERY');
  const [st, setSt] = useState(''); const [et, setEt] = useState('');
  return (
    <section>
      <h2>Slot capacity</h2>
      <label style={field}>Slot instance id<input value={slot} onChange={(e) => setSlot(e.target.value)} /></label>
      <label style={field}>Capacity<input value={cap} onChange={(e) => setCap(e.target.value)} inputMode="numeric" /></label>
      <button disabled={!slot || !cap} onClick={() => void run(async () => {
        await setSlotCapacity(BFF, token, slot, Number(cap)); setNote(`Slot capacity set to ${cap}`);
      })}>Set capacity</button>
      <h2 style={{ marginTop: 24 }}>Slot templates</h2>
      <label style={field}>City id<input value={city} onChange={(e) => setCity(e.target.value)} /></label>
      <label style={field}>Kind
        <select value={kind} onChange={(e) => setKind(e.target.value as 'DELIVERY' | 'PICKUP')}>
          <option>DELIVERY</option><option>PICKUP</option>
        </select>
      </label>
      <label style={field}>Start (HH:MM)<input value={st} onChange={(e) => setSt(e.target.value)} /></label>
      <label style={field}>End (HH:MM)<input value={et} onChange={(e) => setEt(e.target.value)} /></label>
      <button style={btn} disabled={!city || !st || !et} onClick={() => void run(async () => {
        const r = await createSlotTemplate(BFF, token, { city_id: city, kind, start_time: st, end_time: et });
        setNote(`Template ${r.slot_template_id} created`);
      })}>Create template</button>
      <label style={field}>Template id<input value={tmpl} onChange={(e) => setTmpl(e.target.value)} /></label>
      <button style={btn} disabled={!tmpl} onClick={() => void run(async () => { await setSlotTemplateActive(BFF, token, tmpl, false); setNote('Template disabled'); })}>Disable template</button>
    </section>
  );
}

function FinanceTab({ run, setNote }: { run: (f: () => Promise<void>) => Promise<void>; setNote: (s: string) => void }) {
  const token = '';
  const [rows, setRows] = useState<ReconRow[] | null>(null);
  const [settle, setSettle] = useState(''); const [amt, setAmt] = useState(''); const [ref, setRef] = useState('');
  const load = useCallback(() => run(async () => setRows((await financeReconciliation(BFF, token)).items)), [run, token]);
  useEffect(() => { void load(); }, [load]);
  if (!rows) return <p>Loading…</p>;
  return (
    <section>
      <h2>Reconciliation queue ({rows.length})</h2>
      <ul style={{ padding: 0, listStyle: 'none', display: 'grid', gap: 8 }}>
        {rows.map((r) => (
          <li key={r.id} style={{ border: '1px solid #ccc', padding: 10 }}>
            <b>{r.kind}</b> {r.reference} — {r.state} · {paise(r.amount_paise)} · attempts {r.attempts}
            {r.last_error ? <div><small>{r.last_error}</small></div> : null}
            {r.kind === 'REFUND' ? (
              <button style={btn} onClick={() => void run(async () => { await reconcileRefund(BFF, token, r.id); setNote('Reconcile queued'); await load(); })}>Reconcile</button>
            ) : null}
          </li>
        ))}
      </ul>
      <h2 style={{ marginTop: 24 }}>Reserve owner payout</h2>
      <label style={field}>Settlement id<input value={settle} onChange={(e) => setSettle(e.target.value)} /></label>
      <label style={field}>Amount (paise)<input value={amt} onChange={(e) => setAmt(e.target.value)} inputMode="numeric" /></label>
      <label style={field}>Business reference<input value={ref} onChange={(e) => setRef(e.target.value)} /></label>
      <button disabled={!settle || !amt || !ref} onClick={() => void run(async () => {
        const r = await reservePayout(BFF, token, settle, Number(amt), ref);
        setNote(`Payout ${r.payout_id} reserved — worker submits to provider`);
      })}>Reserve payout</button>
    </section>
  );
}

function DispatchTab({ run, setNote }: { run: (f: () => Promise<void>) => Promise<void>; setNote: (s: string) => void }) {
  const token = '';
  const [kind, setKind] = useState('DELIVERY');
  const [item, setItem] = useState(''); const [unit, setUnit] = useState(''); const [visit, setVisit] = useState('');
  const [who, setWho] = useState('');
  return (
    <section>
      <h2>Assign staff task</h2>
      <label style={field}>Kind
        <select value={kind} onChange={(e) => setKind(e.target.value)}>
          {['DELIVERY', 'PICKUP', 'COLLECTION', 'CLEANING', 'INSPECTION'].map((k) => <option key={k}>{k}</option>)}
        </select>
      </label>
      <label style={field}>Order item id<input value={item} onChange={(e) => setItem(e.target.value)} /></label>
      <label style={field}>Unit id<input value={unit} onChange={(e) => setUnit(e.target.value)} /></label>
      <label style={field}>Visit id<input value={visit} onChange={(e) => setVisit(e.target.value)} /></label>
      <label style={field}>Assign to (staff user id)<input value={who} onChange={(e) => setWho(e.target.value)} /></label>
      <button disabled={!who} onClick={() => void run(async () => {
        const r = await assignTask(BFF, token, {
          kind, assigned_to: who,
          ...(item ? { order_item_id: item } : {}),
          ...(unit ? { unit_id: unit } : {}),
          ...(visit ? { visit_id: visit } : {}),
        });
        setNote(`Task ${r.task_id} assigned`);
      })}>Assign</button>
    </section>
  );
}
