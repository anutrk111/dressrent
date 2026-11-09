'use client';
import { Suspense, useEffect, useMemo, useState } from 'react';
import { useRouter, useSearchParams } from 'next/navigation';
import { createCheckout, createPaymentOrder, createQuote, currentAgreement, getCheckoutSession, getListing, getMe, idemKeyFor, listSlots } from '@dressrent/api-client';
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

  useEffect(() => {
    void getMe(BFF, '')
      .then(() => Promise.all([getListing(BFF, listingId), listSlots(BFF, '', 'DELIVERY'), listSlots(BFF, '', 'PICKUP')]))
      .then(([d, ds, ps]) => { setDetail(d.detail); setSlots([...ds.slots, ...ps.slots]); setLoading(false); })
      .catch(() => router.replace(`/login?next=/checkout?listing=${listingId}`));
  }, [listingId, router]);

  const days = start && end ? Math.max(0, Math.ceil((new Date(end).getTime() - new Date(start).getTime()) / 86400000)) : 0;
  const est = detail && days > 0 ? detail.rent_paise * days : 0;

  const resetQuote = () => { setQuoteTotal(null); setSession(''); setHold(null); setPaid(null); setExpired(false); setFailed(false); };
  async function checkout() {
    if (new Date(end) < new Date(start)) { setError('End date must not be before the start date'); return; }
    setError(''); setBusy(true);
    try {
      const idem = idemKeyFor(`checkout:${listingId}:${unit}:${start}:${end}`);
      const q = await createQuote(BFF, '', [{
        unit_id: unit,
        // IST day boundaries — the user picks a date RANGE; instants map to
        // 00:00/23:59:59 +05:30 and serialize to RFC3339 for the backend.
        rental_start: `${start}T00:00:00+05:30`,
        rental_end: `${end}T23:59:59+05:30`,
        ...(delivery ? { delivery_slot_id: delivery } : {}),
        ...(pickup ? { pickup_slot_id: pickup } : {}),
        ...(pincode ? { delivery_pincode: pincode } : {}),
      }], idem);
      setQuoteTotal({ rent: q.total_rent_paise, deposit: q.total_deposit_paise });
      const ag = await currentAgreement(BFF, '', 'CUSTOMER');
      const c = await createCheckout(BFF, '', q.quote_id, ag.agreement_id, idem);
      setSession(c.checkout_session_id);
      setHold({ expiresAt: c.hold_expires_at, serverNow: c.server_now });
      toast.success('Hold created — complete payment before it expires');
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { setBusy(false); }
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
    setError(''); setBusy(true);
    try {
      const p = await createPaymentOrder(BFF, '', session, idemKeyFor(`pay:${session}`));
      setPaid(p.payment_id);
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { setBusy(false); }
  }

  if (loading) return <TableSkeleton />;
  if (!detail) return <EmptyState title="Listing not found" />;

  return (
    <div className="grid gap-6 md:grid-cols-[1fr_360px]">
      <Card><CardHeader><CardTitle>Your rental</CardTitle><CardDescription>{detail.category} — terms v{detail.term_revision}</CardDescription></CardHeader>
        <CardContent className="grid gap-4">
          <FormField label="Size"><SelectRoot value={unit} onValueChange={(v) => { setUnit(v); resetQuote(); }}><SelectTrigger><SelectValue placeholder="Pick a size" /></SelectTrigger>
            <SelectContent>{detail.units.map((u) => <SelectItem key={u.unit_id} value={u.unit_id}>{u.size_label}</SelectItem>)}</SelectContent></SelectRoot></FormField>
          <div className="grid grid-cols-2 gap-3">
            <FormField label="Start date"><Input type="date" value={start} onChange={(e) => { setStart(e.target.value); resetQuote(); }} /></FormField>
            <FormField label="End date"><Input type="date" value={end} onChange={(e) => { setEnd(e.target.value); resetQuote(); }} /></FormField>
          </div>
          <FormField label="Delivery slot"><SelectRoot value={delivery} onValueChange={setDelivery}><SelectTrigger><SelectValue placeholder="Pick delivery window" /></SelectTrigger>
            <SelectContent>{slots.filter((s) => s.kind === 'DELIVERY' && s.remaining > 0).map((s) => <SelectItem key={s.slot_id} value={s.slot_id}>{new Date(s.starts_at).toLocaleString('en-IN', { dateStyle: 'short', timeStyle: 'short' })} ({s.remaining} left)</SelectItem>)}</SelectContent></SelectRoot></FormField>
          <FormField label="Pickup slot"><SelectRoot value={pickup} onValueChange={setPickup}><SelectTrigger><SelectValue placeholder="Pick return window" /></SelectTrigger>
            <SelectContent>{slots.filter((s) => s.kind === 'PICKUP' && s.remaining > 0).map((s) => <SelectItem key={s.slot_id} value={s.slot_id}>{new Date(s.starts_at).toLocaleString('en-IN', { dateStyle: 'short', timeStyle: 'short' })} ({s.remaining} left)</SelectItem>)}</SelectContent></SelectRoot></FormField>
          <FormField label="Delivery pincode"><Input inputMode="numeric" maxLength={6} value={pincode} onChange={(e) => setPincode(e.target.value)} placeholder="492001" /></FormField>
          <div className="flex items-start gap-2 text-sm">
            <CheckboxRoot id="agree" checked={agree} onCheckedChange={(v) => setAgree(v === true)} />
            <Label htmlFor="agree" className="font-normal leading-snug">I accept the current customer agreement terms (snapshot is recorded with my order).</Label>
          </div>
          {expired ? <p role="alert" className="text-sm text-destructive">Hold expired — re-quote to continue.</p> : null}
          {error ? <p role="alert" className="text-sm text-destructive">Error: {error}</p> : null}
          {!hold ? (
            <Button size="lg" loading={busy} disabled={!unit || !start || !end || !agree} onClick={() => void checkout()}>Reserve hold</Button>
          ) : !paid ? (
            <Button size="lg" loading={busy} disabled={expired} onClick={() => void pay()}>Pay <MoneyText paise={quoteTotal ? quoteTotal.rent + quoteTotal.deposit : est + detail.deposit_paise} /></Button>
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
          <div className="flex justify-between font-semibold"><span>Total due now</span><MoneyText paise={quoteTotal ? quoteTotal.rent + quoteTotal.deposit : est + detail.deposit_paise} /></div>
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
