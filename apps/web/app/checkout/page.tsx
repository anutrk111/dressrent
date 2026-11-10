'use client';
import { Suspense, useEffect, useMemo, useRef, useState } from 'react';
import { useRouter, useSearchParams } from 'next/navigation';
import { createCheckout, createPaymentOrder, createQuote, currentAgreement, getCheckoutSession, getListing, getMe, listSlots, istCalendarDate, rentalWindowFromSlots } from '@dressrent/api-client';
import { Badge, Button, Card, CardContent, CardDescription, CardHeader, CardTitle, CheckboxRoot, EmptyState, FormField, Input, Label, MoneyText, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, Separator, TableSkeleton, toast } from '@dressrent/ui';
import { BFF } from '../../lib/session';
import { SiteHeader } from '../../components/site-header';

interface Detail { category: string; rent_paise: number; deposit_paise: number; term_revision: number; units: { unit_id: string; size_label: string }[] }
interface Slot { slot_id: string; kind: string; starts_at: string; ends_at: string; remaining: number }

function Hold({ expiresAt, serverNow, onExpire }: { expiresAt: string; serverNow: string; onExpire: () => void }) {
  const offset = useMemo(() => new Date(serverNow).getTime() - Date.now(), [serverNow]);
  const [left, setLeft] = useState(0);
  useEffect(() => {
    const tick = () => {
      const ms = new Date(expiresAt).getTime() - (Date.now() + offset);
      setLeft(Math.max(0, Math.floor(ms / 1000)));
      if (ms <= 0) onExpire();
    };
    tick();
    const t = setInterval(tick, 1000);
    return () => clearInterval(t);
  }, [expiresAt, offset, onExpire]);
  const m = Math.floor(left / 60), s = left % 60;
  return <Badge variant={left < 120 ? 'warning' : 'success'} className="text-sm tabular-nums">Hold: {m}:{String(s).padStart(2, '0')}</Badge>;
}

function CheckoutInner() {
  const router = useRouter();
  const params = useSearchParams();
  const listingId = params.get('listing') ?? '';
  const [detail, setDetail] = useState<Detail | null>(null);
  const [slots, setSlots] = useState<Slot[]>([]);
  const [unit, setUnit] = useState('');
  const [start, setStart] = useState('');
  const [end, setEnd] = useState('');
  const [delivery, setDelivery] = useState('');
  const [pickup, setPickup] = useState('');
  const [pincode, setPincode] = useState('');
  const [agree, setAgree] = useState(false);
  const [hold, setHold] = useState<{ expiresAt: string; serverNow: string } | null>(null);
  const [session, setSession] = useState('');
  const [paid, setPaid] = useState<string | null>(null);
  const [confirmed, setConfirmed] = useState<string | null>(null);
  const [quoteTotal, setQuoteTotal] = useState<{ rent: number; deposit: number } | null>(null);
  const [failed, setFailed] = useState(false);
  const [expired, setExpired] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  // Per-component keys: remain stable across a timeout, never leak between users.
  const quoteKey = useRef<string | null>(null);
  const holdKey = useRef<string | null>(null);
  const paymentKey = useRef<string | null>(null);
  const requestInFlight = useRef(false);

  useEffect(() => {
    void getMe(BFF, '')
      .then(() => Promise.all([getListing(BFF, listingId), listSlots(BFF, '', 'DELIVERY'), listSlots(BFF, '', 'PICKUP')]))
      .then(([d, ds, ps]) => { setDetail(d.detail); setSlots([...ds.slots, ...ps.slots]); setLoading(false); })
      .catch(() => router.replace(`/login?next=/checkout?listing=${listingId}`));
  }, [listingId, router]);

  const days = start && end ? Math.max(0, Math.ceil((new Date(end).getTime() - new Date(start).getTime()) / 86400000)) : 0;
  const est = detail && days > 0 ? detail.rent_paise * days : 0;

  const resetQuote = () => {
    // Clearing React state does not release server reservations.
    if (hold && !expired) return;
    setQuoteTotal(null); setSession(''); setHold(null); setPaid(null);
    setConfirmed(null); setExpired(false); setFailed(false);
    quoteKey.current = null; holdKey.current = null; paymentKey.current = null;
  };
  async function checkout() {
    if (requestInFlight.current || hold) return;
    requestInFlight.current = true;
    setError(''); setBusy(true);
    try {
      if (!delivery || !pickup || !/^\d{6}$/.test(pincode)) throw new Error('SELECT_DELIVERY_PICKUP_AND_PINCODE');
      const ds = slots.find((s) => s.kind === 'DELIVERY' && s.slot_id === delivery && s.remaining > 0);
      const ps = slots.find((s) => s.kind === 'PICKUP' && s.slot_id === pickup && s.remaining > 0);
      if (!ds || !ps) throw new Error('SLOT_UNAVAILABLE');
      const range = rentalWindowFromSlots(ds, ps, start, end);
      const q = await createQuote(BFF, '', [{
        unit_id: unit,
        ...range,
        delivery_slot_id: delivery,
        pickup_slot_id: pickup,
        // Shared visit labels — server scopes per user+kind+slot (P0-01).
        delivery_visit_key: 'delivery',
        pickup_visit_key: 'pickup',
        delivery_pincode: pincode,
      }], quoteKey.current ??= crypto.randomUUID());
      setQuoteTotal({ rent: q.total_rent_paise, deposit: q.total_deposit_paise });
      const ag = await currentAgreement(BFF, '', 'CUSTOMER');
      const c = await createCheckout(BFF, '', q.quote_id, ag.agreement_id, holdKey.current ??= crypto.randomUUID());
      setSession(c.checkout_session_id);
      setHold({ expiresAt: c.hold_expires_at, serverNow: c.server_now });
      toast.success('Hold created — complete payment before it expires');
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { requestInFlight.current = false; setBusy(false); }
  }

  useEffect(() => {
    if (!paid || !session) return;
    const t = setInterval(() => {
      void getCheckoutSession(BFF, '', session).then((s) => {
        if (s.state === 'CONFIRMED' && s.order_id) { setConfirmed(s.order_id); }
        if (s.state === 'EXPIRED' || s.payment_state === 'FAILED') setFailed(true);
      }).catch(() => {});
    }, 2500);
    return () => clearInterval(t);
  }, [paid, session]);

  async function pay() {
    if (requestInFlight.current || !hold || expired || failed || !quoteTotal) return;
    requestInFlight.current = true;
    setError(''); setBusy(true);
    try {
      const p = await createPaymentOrder(BFF, '', session, paymentKey.current ??= crypto.randomUUID());
      if (p.amount_paise !== quoteTotal.rent + quoteTotal.deposit) {
        setFailed(true);
        throw new Error('PAYMENT_AMOUNT_MISMATCH');
      }
      setPaid(p.payment_id);
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { requestInFlight.current = false; setBusy(false); }
  }

  if (loading) return <TableSkeleton />;
  if (!detail) return <EmptyState title="Listing not found" />;

  return (
    <div className="grid gap-6 md:grid-cols-[1fr_360px]">
      <Card><CardHeader><CardTitle>Your rental</CardTitle><CardDescription>{detail.category} — terms v{detail.term_revision}</CardDescription></CardHeader>
        <CardContent className="grid gap-4">
          <FormField label="Size"><SelectRoot disabled={!!hold || busy} value={unit} onValueChange={(v) => { setUnit(v); resetQuote(); }}><SelectTrigger><SelectValue placeholder="Pick a size" /></SelectTrigger>
            <SelectContent>{detail.units.map((u) => <SelectItem key={u.unit_id} value={u.unit_id}>{u.size_label}</SelectItem>)}</SelectContent></SelectRoot></FormField>
          <div className="grid grid-cols-2 gap-3">
            <FormField label="Start date"><Input type="date" disabled={!!hold || busy} value={start} onChange={(e) => { setStart(e.target.value); setDelivery(''); resetQuote(); }} /></FormField>
            <FormField label="End date"><Input type="date" disabled={!!hold || busy} value={end} onChange={(e) => { setEnd(e.target.value); setPickup(''); resetQuote(); }} /></FormField>
          </div>
          <FormField label="Delivery slot"><SelectRoot disabled={!!hold || busy} value={delivery} onValueChange={(v) => { setDelivery(v); resetQuote(); }}><SelectTrigger><SelectValue placeholder="Pick delivery window" /></SelectTrigger>
            <SelectContent>{slots.filter((s) => s.kind === 'DELIVERY' && s.remaining > 0 && start && istCalendarDate(s.starts_at) === start).map((s) => <SelectItem key={s.slot_id} value={s.slot_id}>{new Date(s.starts_at).toLocaleString('en-IN', { dateStyle: 'short', timeStyle: 'short' })} ({s.remaining} left)</SelectItem>)}</SelectContent></SelectRoot></FormField>
          <FormField label="Pickup slot"><SelectRoot disabled={!!hold || busy} value={pickup} onValueChange={(v) => { setPickup(v); resetQuote(); }}><SelectTrigger><SelectValue placeholder="Pick return window" /></SelectTrigger>
            <SelectContent>{slots.filter((s) => s.kind === 'PICKUP' && s.remaining > 0 && end && istCalendarDate(s.starts_at) === end).map((s) => <SelectItem key={s.slot_id} value={s.slot_id}>{new Date(s.starts_at).toLocaleString('en-IN', { dateStyle: 'short', timeStyle: 'short' })} ({s.remaining} left)</SelectItem>)}</SelectContent></SelectRoot></FormField>
          <FormField label="Delivery pincode"><Input inputMode="numeric" disabled={!!hold || busy} maxLength={6} value={pincode} onChange={(e) => { setPincode(e.target.value); resetQuote(); }} placeholder="492001" /></FormField>
          <div className="flex items-start gap-2 text-sm">
            <CheckboxRoot id="agree" disabled={!!hold || busy} checked={agree} onCheckedChange={(v) => setAgree(v === true)} />
            <Label htmlFor="agree" className="font-normal leading-snug">I accept the current customer agreement terms (snapshot is recorded with my order).</Label>
          </div>
          {expired ? <><p role="alert" className="text-sm text-destructive">Hold expired — start a fresh quote.</p><Button variant="secondary" onClick={resetQuote}>Start new quote</Button></> : null}
          {error ? <p role="alert" className="text-sm text-destructive">Error: {error}</p> : null}
          {!hold ? (
            <Button size="lg" loading={busy} disabled={busy || !unit || !start || !end || !delivery || !pickup || !/^\d{6}$/.test(pincode) || !agree} onClick={() => void checkout()}>Reserve hold</Button>
          ) : !paid ? (
            <Button size="lg" loading={busy} disabled={busy || expired || failed || !quoteTotal} onClick={() => void pay()}>Pay <MoneyText paise={quoteTotal ? quoteTotal.rent + quoteTotal.deposit : 0} /></Button>
          ) : confirmed ? (
            <Button onClick={() => router.push(`/orders/${confirmed}`)}>View order</Button>
          ) : (
            <Button variant="secondary" onClick={() => router.push('/account')}>View my orders</Button>
          )}
        </CardContent></Card>
      <Card className="h-fit"><CardHeader><CardTitle className="text-base">Summary</CardTitle></CardHeader>
        <CardContent className="grid gap-2 text-sm">
          <div className="flex justify-between"><span className="text-muted-foreground">Rent ({quoteTotal ? 'server quote' : `${days} days estimate`})</span><MoneyText paise={quoteTotal?.rent ?? est} /></div>
          <div className="flex justify-between"><span className="text-muted-foreground">Deposit (refundable)</span><MoneyText paise={quoteTotal?.deposit ?? detail.deposit_paise} /></div>
          <Separator className="my-1" />
          <div className="flex justify-between font-semibold"><span>{quoteTotal ? 'Total due now' : 'Estimated total only'}</span>{quoteTotal ? <MoneyText paise={quoteTotal.rent + quoteTotal.deposit} /> : <span>Confirm dates and slots for final price</span>}</div>
          {hold ? <Hold expiresAt={hold.expiresAt} serverNow={hold.serverNow} onExpire={() => setExpired(true)} /> : null}
          {paid && !confirmed && !failed ? <Badge variant="info">Payment initiated — verifying with provider…</Badge> : null}
          {confirmed ? <Badge variant="success">Payment confirmed — order placed</Badge> : null}
          {failed ? <Badge variant="destructive">Payment failed or hold expired — re-quote to retry</Badge> : null}
        </CardContent></Card>
    </div>
  );
}

export default function CheckoutPage() {
  return (
    <>
      <SiteHeader />
      <main className="mx-auto max-w-5xl px-4 py-8">
        <Suspense fallback={<TableSkeleton />}><CheckoutInner /></Suspense>
      </main>
    </>
  );
}
