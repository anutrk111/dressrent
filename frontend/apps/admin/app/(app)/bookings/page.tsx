'use client';
import { useEffect, useMemo, useState } from 'react';
import { createDeskBooking, listDressBookings, type DressBooking } from '@dressrent/api-client';
import { BookingCalendar } from '../../../components/booking-calendar';
import { BOOKINGS, type BookingFilter } from '../../../lib/panel-sample';
import { BFF } from '../../../lib/session';
import { Card, Notice, Panel, SampleButton, TitleRow, WineButton, fieldClass } from '../../../components/panel';

const FILTERS: BookingFilter[] = ['All', 'Women', 'Men', 'Lehenga', 'Saree', 'Fusion wear', 'Sherwani', 'Bandhgala', 'Occasion'];
const GROUPS = ['Token paid', 'Balance due', 'Ready to dispatch'] as const;

export default function Bookings() {
  const [filter, setFilter] = useState<BookingFilter>('All');
  const [selected, setSelected] = useState('OX-1121-0156');
  const [settle, setSettle] = useState<'full' | 'custom' | 'waive'>('full');
  const [custom, setCustom] = useState('');
  const [reason, setReason] = useState('');
  const [notice, setNotice] = useState('');
  const [calendar, setCalendar] = useState(false);
  const [creating, setCreating] = useState(false);
  const [cursor, setCursor] = useState(() => new Date(2026, 10, 1));
  const [live, setLive] = useState<DressBooking[]>([]);
  const [reload, setReload] = useState(0);
  const cards = useMemo(() => BOOKINGS.filter((card) => filter === 'All' || card.categories.includes(filter)), [filter]);
  const current = BOOKINGS.find((card) => card.id === selected);
  const picked = live.find((row) => row.id === selected);
  const desk = live.filter((row) => row.source === 'desk');
  const websiteRows = live.filter((row) => row.source !== 'desk');
  const events = useMemo(() => [
    ...cards.map((card) => ({ id: card.id, title: card.title, start: card.start, end: card.end })),
    ...live.map((row) => ({
      id: row.id,
      title: row.name,
      start: row.start_date,
      end: row.end_date,
      source: row.source === 'desk' ? 'desk' as const : 'website' as const,
    })),
  ], [cards, live]);
  useEffect(() => {
    let gone = false;
    void listDressBookings(BFF, '')
      .then((res) => { if (!gone) setLive(res.bookings); })
      .catch(() => { if (!gone) setLive([]); });
    return () => { gone = true; };
  }, [reload]);
  const refund = settle === 'waive' ? 1100 : settle === 'custom' && Number(custom) > 0 ? Math.max(0, 1100 - Number(custom)) : 990;

  return (
    <Panel>
      <TitleRow title="Bookings">
        <SampleButton onClick={() => setCalendar((open) => !open)}>{calendar ? 'List view' : 'Calendar view'}</SampleButton>
        <SampleButton dark onClick={() => { setCreating(true); setNotice(''); }}>+ New booking</SampleButton>
      </TitleRow>
      {notice ? <Notice>{notice}</Notice> : null}
      <div className="flex flex-wrap gap-2">
        {FILTERS.map((item) => (
          <button key={item} type="button" onClick={() => setFilter(item)} className={`rounded-full px-3 py-1 text-sm ${filter === item ? 'bg-[#1c1917] text-white' : 'bg-white text-[#1c1917]'}`}>{item}</button>
        ))}
      </div>
      <div className="grid gap-3 lg:grid-cols-[1.15fr_0.85fr]">
        <div className="grid gap-4">
          {!calendar && desk.length > 0 ? (
            <section>
              <h2 className="mb-2 text-sm font-medium">Other than website <span className="text-[#8d867e]">{desk.length}</span></h2>
              <div className="grid gap-2 sm:grid-cols-2">
                {desk.map((row) => (
                  <button key={row.id} type="button" onClick={() => setSelected(row.id)} className={`rounded-2xl bg-white p-3 text-left ${picked?.id === row.id ? 'ring-2 ring-[#8a6412]' : ''}`}>
                    <p className="text-xs text-[#8a6412]">Desk</p>
                    <p className="mt-1 font-medium">{row.name}</p>
                    <p className="mt-1 text-xs text-[#6f6862]">{row.start_date} – {row.end_date}</p>
                    <p className="mt-2 text-xs text-[#6f6862]">Size {row.size} · Qty {row.qty}</p>
                  </button>
                ))}
              </div>
            </section>
          ) : null}
          {!calendar && websiteRows.length > 0 ? (
            <section>
              <h2 className="mb-2 text-sm font-medium">Website enquire <span className="text-[#8d867e]">{websiteRows.length}</span></h2>
              <div className="grid gap-2 sm:grid-cols-2">
                {websiteRows.map((row) => (
                  <button key={row.id} type="button" onClick={() => setSelected(row.id)} className={`rounded-2xl bg-white p-3 text-left ${picked?.id === row.id ? 'ring-2 ring-[#161311]' : ''}`}>
                    <p className="text-xs text-[#8d867e]">Website</p>
                    <p className="mt-1 font-medium">{row.name}</p>
                    <p className="mt-1 text-xs text-[#6f6862]">{row.start_date} – {row.end_date}</p>
                    <p className="mt-2 text-xs text-[#6f6862]">Size {row.size} · Qty {row.qty}</p>
                  </button>
                ))}
              </div>
            </section>
          ) : null}
          {calendar ? (
            <BookingCalendar
              year={cursor.getFullYear()}
              month={cursor.getMonth()}
              items={events}
              selected={selected}
              onSelect={setSelected}
              onShift={(delta) => setCursor((currentDate) => new Date(currentDate.getFullYear(), currentDate.getMonth() + delta, 1))}
            />
          ) : GROUPS.map((group) => {
            const rows = cards.filter((card) => card.group === group);
            if (rows.length === 0) return null;
            return (
              <section key={group}>
                <h2 className="mb-2 text-sm font-medium">{group} <span className="text-[#8d867e]">{rows.length}</span></h2>
                <div className="grid gap-2 sm:grid-cols-2">
                  {rows.map((card) => (
                    <button key={card.id} type="button" onClick={() => setSelected(card.id)} className={`rounded-2xl bg-white p-3 text-left ${current?.id === card.id ? 'ring-2 ring-[#8d234c]' : ''}`}>
                      <p className="text-xs text-[#8d867e]">{card.id}</p>
                      <p className="mt-1 font-medium">{card.title}</p>
                      <p className="mt-1 text-xs text-[#6f6862]">{card.when}</p>
                      <p className={`mt-2 text-xs ${card.tone === 'due' ? 'text-[#8a6412]' : card.tone === 'packing' ? 'text-[#8a6412]' : card.tone === 'qc' ? 'text-[#1d7a43]' : 'text-[#8d234c]'}`}>{card.note}</p>
                    </button>
                  ))}
                </div>
              </section>
            );
          })}
          {cards.length === 0 ? <p className="text-sm text-[#8d867e]">No sample bookings in this filter.</p> : null}
        </div>
        {creating ? (
          <DeskForm
            onCancel={() => setCreating(false)}
            onSaved={(id, start) => {
              setCreating(false);
              setSelected(id);
              setCalendar(true);
              const [year, month] = start.split('-').map(Number);
              if (year && month) setCursor(new Date(year, month - 1, 1));
              setReload((n) => n + 1);
              setNotice('Saved. This booking did not come from the website.');
            }}
            onError={(message) => setNotice(message)}
          />
        ) : picked?.source === 'desk' ? (
          <Card>
            <p className="text-xs text-[#8a6412]">Other than website</p>
            <h2 className="mt-1 text-xl font-semibold">{picked.name}</h2>
            <p className="mt-2 text-sm text-[#6f6862]">{picked.start_date} – {picked.end_date}</p>
            <p className="mt-3 text-sm">Size {picked.size} · Qty {picked.qty}</p>
            <p className="mt-4 text-xs text-[#8d867e]">Entered by the team. This is not a website enquire and not a paid order.</p>
          </Card>
        ) : picked ? (
          <Card>
            <p className="text-xs text-[#8d867e]">Website enquire</p>
            <h2 className="mt-1 text-xl font-semibold">{picked.name}</h2>
            <p className="mt-2 text-sm text-[#6f6862]">{picked.start_date} – {picked.end_date}</p>
            <p className="mt-3 text-sm">Size {picked.size} · Qty {picked.qty}</p>
            <p className="mt-4 text-xs text-[#8d867e]">Saved from Enquire now. This is not a paid order.</p>
          </Card>
        ) : current?.id === 'OX-1121-0156' ? <RaniDetail onNotice={setNotice} /> : current ? (
          <Card>
            <p className="text-xs text-[#8d867e]">{current.id}</p>
            <h2 className="mt-1 text-xl font-semibold">{current.title}</h2>
            <p className="mt-2 text-sm text-[#6f6862]">{current.when}</p>
            <p className="mt-3 text-sm">{current.note}</p>
            <p className="mt-4 text-xs text-[#8d867e]">Sample card only. The full bill on this screen is the Rani pink bridal lehenga.</p>
          </Card>
        ) : null}
      </div>
      <Card>
        <div className="mb-3 flex items-center justify-between">
          <h2 className="font-semibold">Late return settlement</h2>
          <span className="text-xs text-[#a33b55]">1 open case</span>
        </div>
        <div className="grid gap-4 lg:grid-cols-[1fr_1fr_0.8fr]">
          <div className="text-sm">
            <p className="text-xs text-[#8d867e]">OX-1030-0128 · C-2141 · Seepat Road</p>
            <p className="mt-1 font-medium">Gold kundan necklace set</p>
            <dl className="mt-3 grid grid-cols-2 gap-y-1 text-xs">
              <dt>Was due back</dt><dd>6 Nov</dd>
              <dt>Days late</dt><dd>1 (pickup today)</dd>
              <dt>Rent</dt><dd>₹1,100</dd>
              <dt>Deposit held</dt><dd>₹1,100</dd>
            </dl>
            <p className="mt-3 text-xs text-[#6f6862]">Late fee as per rule<br />10% of rent × 1 day = ₹110</p>
          </div>
          <fieldset className="grid gap-2 text-sm">
            <legend className="mb-1 font-medium">Settle as</legend>
            <label className="flex items-center gap-2"><input type="radio" name="settle" checked={settle === 'full'} onChange={() => setSettle('full')} />Charge full late fee <span className="ml-auto">₹110</span></label>
            <label className="flex items-center gap-2"><input type="radio" name="settle" checked={settle === 'custom'} onChange={() => setSettle('custom')} />Reduce to a custom amount <input aria-label="Custom late fee" value={custom} onChange={(event) => setCustom(event.target.value)} className="ml-auto h-8 w-16 rounded-lg border border-[#e6dfd4] px-2" /></label>
            <label className="flex items-center gap-2"><input type="radio" name="settle" checked={settle === 'waive'} onChange={() => setSettle('waive')} />Waive late fee <span className="ml-auto">₹0</span></label>
            <label className="mt-2 grid gap-1 text-xs text-[#6f6862]">Reason (shown in customer's bill)
              <input value={reason} onChange={(event) => setReason(event.target.value)} placeholder="e.g. customer informed in advance, rider delay" className="h-10 rounded-xl border border-[#e6dfd4] px-3 text-sm" />
            </label>
          </fieldset>
          <div className="rounded-xl bg-[#f7f3ec] p-3 text-sm">
            <p className="font-medium">Settlement</p>
            <p className="mt-2 flex justify-between">Deposit held <span>₹1,100</span></p>
            <p className="flex justify-between text-[#a33b55]">Late fee <span>− ₹{settle === 'waive' ? 0 : settle === 'custom' && Number(custom) > 0 ? Number(custom) : 110}</span></p>
            <p className="flex justify-between">Damage (after QC) <span>₹0</span></p>
            <p className="mt-2 font-medium">Refund to customer <span className="float-right">₹{refund.toLocaleString('en-IN')}</span></p>
            <WineButton onClick={() => setNotice(`Sample only. ₹${refund.toLocaleString('en-IN')} was not refunded.`)}>Settle & refund ₹{refund.toLocaleString('en-IN')}</WineButton>
            <p className="mt-2 text-[11px] text-[#6f6862]">Late fee split 50-50: seller ₹55 · OutfiX ₹55<br />Customer gets the updated bill on WhatsApp</p>
          </div>
        </div>
      </Card>
    </Panel>
  );
}

function nextDay(iso: string) {
  const date = new Date(`${iso}T00:00:00`);
  date.setDate(date.getDate() + 1);
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${date.getFullYear()}-${month}-${day}`;
}

function DeskForm({ onCancel, onSaved, onError }: { onCancel: () => void; onSaved: (id: string, start: string) => void; onError: (message: string) => void }) {
  const [name, setName] = useState('');
  const [size, setSize] = useState('M');
  const [qty, setQty] = useState(1);
  const [start, setStart] = useState('');
  const [end, setEnd] = useState('');
  const [saving, setSaving] = useState(false);
  const ready = name.trim().length > 0 && size.trim().length > 0 && start.length > 0 && end > start;
  return (
    <Card>
      <p className="text-xs text-[#8a6412]">Other than website</p>
      <h2 className="mt-1 text-xl font-semibold">New booking</h2>
      <p className="mt-2 text-sm text-[#6f6862]">For a call, WhatsApp, or a walk-in. Website Enquire now stays on its own path.</p>
      <form
        className="mt-4 grid gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (!ready || saving) return;
          setSaving(true);
          void createDeskBooking(BFF, '', { name: name.trim(), size: size.trim(), qty, start_date: start, end_date: end })
            .then((saved) => onSaved(saved.id, start))
            .catch(() => onError('Could not save this booking.'))
            .finally(() => setSaving(false));
        }}
      >
        <label className="grid gap-1 text-xs text-[#6f6862]">Outfit
          <input value={name} onChange={(event) => setName(event.target.value)} maxLength={80} required className={fieldClass} />
        </label>
        <label className="grid gap-1 text-xs text-[#6f6862]">Size
          <input value={size} onChange={(event) => setSize(event.target.value)} maxLength={40} required className={fieldClass} />
        </label>
        <label className="grid gap-1 text-xs text-[#6f6862]">Quantity
          <select value={qty} onChange={(event) => setQty(Number(event.target.value))} className={fieldClass}>
            <option value={1}>1</option>
            <option value={2}>2</option>
            <option value={3}>3</option>
          </select>
        </label>
        <label className="grid gap-1 text-xs text-[#6f6862]">Start date
          <input type="date" value={start} onChange={(event) => setStart(event.target.value)} required className={fieldClass} />
        </label>
        <label className="grid gap-1 text-xs text-[#6f6862]">End date
          <input type="date" value={end} min={start ? nextDay(start) : undefined} onChange={(event) => setEnd(event.target.value)} required className={fieldClass} />
        </label>
        <div className="flex gap-2">
          <button type="submit" disabled={!ready || saving} className="rounded-xl bg-[#8d234c] px-3.5 py-2 text-sm font-medium text-white disabled:opacity-50">Save booking</button>
          <SampleButton onClick={onCancel}>Cancel</SampleButton>
        </div>
      </form>
    </Card>
  );
}

function RaniDetail({ onNotice }: { onNotice: (message: string) => void }) {
  return (
    <Card>
      <p className="text-xs text-[#8d867e]">OX-1121-0156 · Booked 8 Nov</p>
      <h2 className="mt-1 text-2xl font-semibold">Rani pink bridal lehenga</h2>
      <div className="mt-3 grid h-28 place-items-center rounded-xl bg-[repeating-linear-gradient(135deg,#f6f1e8_0_10px,#efe6d8_10px_20px)] text-xs text-[#8d867e]">Outfit photo</div>
      <dl className="mt-4 grid grid-cols-2 gap-y-2 text-sm">
        <div><dt className="text-xs text-[#8d867e]">Rental window</dt><dd>21–23 Nov</dd></div>
        <div><dt className="text-xs text-[#8d867e]">Event</dt><dd>Wedding, 22 Nov</dd></div>
        <div><dt className="text-xs text-[#8d867e]">Customer</dt><dd>C-2087 · +91 98••• ••410</dd></div>
        <div><dt className="text-xs text-[#8d867e]">Seller</dt><dd>Neha Agrawal · S-104 · +91 98270 00104</dd></div>
        <div><dt className="text-xs text-[#8d867e]">Size</dt><dd>M · waist 30</dd></div>
        <div><dt className="text-xs text-[#8d867e]">Alterations</dt><dd>Allowed by seller</dd></div>
      </dl>
      <p className="mt-3 text-xs text-[#6f6862]">Seller pickup address · admin only, never shown to buyer<br />House 21, Shubham Vihar, Bilaspur</p>
      <dl className="mt-4 grid gap-1 border-t border-[#f1ebe3] pt-3 text-sm">
        <div className="flex justify-between"><dt>Rent</dt><dd>₹4,500</dd></div>
        <div className="flex justify-between"><dt>Security deposit (= rent)</dt><dd>₹4,500</dd></div>
        <div className="flex justify-between"><dt>Delivery</dt><dd>Free · order above ₹2,000</dd></div>
        <div className="flex justify-between text-[#1d7a43]"><dt>Token paid · 15%</dt><dd>− ₹675</dd></div>
        <div className="mt-1 flex justify-between font-semibold"><dt>Balance due by 14 Nov</dt><dd>₹8,325</dd></div>
      </dl>
      <p className="mt-2 text-[11px] text-[#6f6862]">If cancelled: token kept, split ₹338 seller · ₹337 OutfiX</p>
      <ol className="mt-4 space-y-1 text-xs text-[#6f6862]">
        <li>8 Nov · Token ₹675 received (UPI)</li>
        <li>11 Nov · Auto-reminder for balance</li>
        <li>20 Nov · Fitting trial + delivery</li>
        <li>24 Nov · Pickup, QC, deposit refund</li>
      </ol>
      <div className="mt-4 flex gap-2">
        <WineButton onClick={() => onNotice('Sample only. No balance link was sent.')}>Send balance link</WineButton>
        <SampleButton onClick={() => onNotice('Sample only. The dates were not changed.')}>Reschedule</SampleButton>
      </div>
      <button type="button" className="mt-3 text-sm text-[#a33b55]" onClick={() => onNotice('Sample only. This booking was not cancelled.')}>Cancel booking</button>
    </Card>
  );
}
