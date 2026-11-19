'use client';
import { useState } from 'react';
import { AREAS, WHATSAPP } from '../../../lib/panel-sample';
import { Card, Notice, Panel, WineButton, fieldClass } from '../../../components/panel';

const START = {
  token: '15',
  minimum: '299',
  deposit: 'Equal to rent',
  balance: '7',
  period: '3',
  late: '10',
  commission: '70',
  sale: '',
  cycle: 'Weekly · Tuesday',
  payAfter: 'Outfit returned and QC passed',
  city: 'Bilaspur, Chhattisgarh',
  delivery: '100',
  free: '2000',
  settle: true,
  hideSeller: true,
  hideBuyer: true,
  mask: true,
  sellerCode: false,
};

export default function Settings() {
  const [form, setForm] = useState(START);
  const [areas, setAreas] = useState(AREAS);
  const [area, setArea] = useState('');
  const [messages, setMessages] = useState(WHATSAPP.map(() => true));
  const [notice, setNotice] = useState('');
  const set = (key: keyof typeof START, value: string | boolean) => setForm((current) => ({ ...current, [key]: value }));
  return (
    <Panel>
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-[32px] leading-none font-semibold tracking-tight">Settings</h1>
        </div>
        <WineButton onClick={() => setNotice('Saved on this screen only. Real booking rules are unchanged.')}>Save changes</WineButton>
      </div>
      {notice ? <Notice>{notice}</Notice> : null}
      <div className="grid gap-3 lg:grid-cols-2">
        <Card>
          <h2 className="font-semibold">Booking & payment rules</h2>
          <div className="mt-3 grid grid-cols-2 gap-3">
            <label className="grid gap-1 text-xs text-[#6f6862]">Booking token (%)<input className={fieldClass} value={form.token} onChange={(event) => set('token', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Minimum token (₹)<input className={fieldClass} value={form.minimum} onChange={(event) => set('minimum', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Security deposit
              <select className={fieldClass} value={form.deposit} onChange={(event) => set('deposit', event.target.value)}>
                <option>Equal to rent</option>
                <option>Fixed amount</option>
              </select>
            </label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Balance due (days before rental)<input className={fieldClass} value={form.balance} onChange={(event) => set('balance', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Default rental period (days)<input className={fieldClass} value={form.period} onChange={(event) => set('period', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Late fee (% of rent per day)<input className={fieldClass} value={form.late} onChange={(event) => set('late', event.target.value)} /></label>
          </div>
          <p className="mt-3 text-xs text-[#6f6862]">Cancelled-booking token and late fees are split</p>
          <div className="mt-2 grid grid-cols-2 gap-2 text-sm">
            <span className="rounded-xl bg-[#1c1917] px-3 py-2 text-center text-white">Seller 50%</span>
            <span className="rounded-xl bg-[#8d234c] px-3 py-2 text-center text-white">OutfiX 50%</span>
          </div>
          <label className="mt-3 flex items-center justify-between gap-3 text-sm">Admin can settle late fees (charge, reduce or waive) before refunding deposit
            <input type="checkbox" checked={form.settle} onChange={(event) => set('settle', event.target.checked)} className="size-5 accent-[#8d234c]" />
          </label>
        </Card>
        <Card>
          <h2 className="font-semibold">Commission & seller payouts</h2>
          <div className="mt-3 grid grid-cols-2 gap-3">
            <label className="grid gap-1 text-xs text-[#6f6862]">OutfiX commission on rent (%)<input className={fieldClass} value={form.commission} onChange={(event) => set('commission', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Commission on sale (%)<input className={fieldClass} value={form.sale} placeholder="Set your rate" onChange={(event) => set('sale', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Payout cycle
              <select className={fieldClass} value={form.cycle} onChange={(event) => set('cycle', event.target.value)}>
                <option>Weekly · Tuesday</option>
                <option>Monthly</option>
              </select>
            </label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Pay seller after
              <select className={fieldClass} value={form.payAfter} onChange={(event) => set('payAfter', event.target.value)}>
                <option>Outfit returned and QC passed</option>
                <option>After the event date</option>
              </select>
            </label>
          </div>
          <p className="mt-3 text-xs leading-5 text-[#6f6862]">Seller gets 30% of the rent, OutfiX keeps 70%. On a buyer cancellation the token is split 50% seller · 50% OutfiX. Commission on sale is not set yet.</p>
        </Card>
        <Card>
          <h2 className="font-semibold">Delivery</h2>
          <div className="mt-3 grid grid-cols-2 gap-3">
            <label className="grid gap-1 text-xs text-[#6f6862]">City<input className={fieldClass} value={form.city} onChange={(event) => set('city', event.target.value)} /></label>
            <label className="grid gap-1 text-xs text-[#6f6862]">Delivery + pickup charge (₹)<input className={fieldClass} value={form.delivery} onChange={(event) => set('delivery', event.target.value)} /></label>
            <label className="col-span-2 grid gap-1 text-xs text-[#6f6862]">Free delivery when order is at least (₹)<input className={fieldClass} value={form.free} onChange={(event) => set('free', event.target.value)} /></label>
          </div>
          <p className="mt-3 text-xs text-[#6f6862]">Time slots · 6 stops per slot</p>
          <div className="mt-2 flex flex-wrap gap-2 text-xs">
            {['9–11 am', '12–2 pm', '4–6 pm', '6–8 pm'].map((slot) => <span key={slot} className="rounded-full bg-[#f7f3ec] px-3 py-1">{slot}</span>)}
          </div>
          <p className="mt-3 text-xs text-[#6f6862]">Service areas</p>
          <div className="mt-2 flex flex-wrap gap-2">
            {areas.map((name) => <span key={name} className="rounded-full bg-[#f7f3ec] px-3 py-1 text-xs">{name}</span>)}
            <form onSubmit={(event) => { event.preventDefault(); if (!area.trim()) return; setAreas((current) => [...current, area.trim()]); setArea(''); }} className="flex gap-1">
              <input aria-label="New area" value={area} onChange={(event) => setArea(event.target.value)} placeholder="+ Add area" className="h-7 w-24 rounded-full border border-[#e6dfd4] px-2 text-xs" />
            </form>
          </div>
        </Card>
        <Card>
          <h2 className="font-semibold">Categories</h2>
          <ul className="mt-3 grid gap-2 text-sm">
            <li className="rounded-xl bg-[#f7f3ec] p-3"><b>Women</b><p className="text-xs text-[#6f6862]">Lehenga · Saree · Fusion wear</p></li>
            <li className="rounded-xl bg-[#f7f3ec] p-3"><b>Men</b><p className="text-xs text-[#6f6862]">Sherwani · Bandhgala</p></li>
            <li className="rounded-xl bg-[#f7f3ec] p-3"><b>Occasion</b><p className="text-xs text-[#6f6862]">Bridal · Reception · Sangeet · Cocktail · Haldi & mehendi · Festive · Evening · Groom</p></li>
            <li className="rounded-xl bg-[#f7f3ec] p-3"><b>Couture</b><p className="text-xs text-[#6f6862]">New arrivals</p></li>
          </ul>
        </Card>
        <Card>
          <h2 className="font-semibold">Privacy</h2>
          <ul className="mt-3 grid gap-3 text-sm">
            <Toggle label="Hide seller identity from buyers" checked={form.hideSeller} onChange={(value) => set('hideSeller', value)} />
            <Toggle label="Hide buyer details from sellers" checked={form.hideBuyer} onChange={(value) => set('hideBuyer', value)} />
            <Toggle label="Mask phone numbers for riders and staff" checked={form.mask} onChange={(value) => set('mask', value)} />
            <Toggle label="Show seller code on invoice" checked={form.sellerCode} onChange={(value) => set('sellerCode', value)} />
          </ul>
        </Card>
        <Card>
          <div className="flex items-center justify-between">
            <h2 className="font-semibold">WhatsApp notifications</h2>
            <button type="button" className="text-xs text-[#8d234c]" onClick={() => setNotice('Sample only. Message templates were not opened.')}>See message templates</button>
          </div>
          <ul className="mt-3 grid gap-3 text-sm">
            {WHATSAPP.map((label, index) => (
              <Toggle key={label} label={label} checked={messages[index] ?? false} onChange={(value) => setMessages((current) => current.map((item, itemIndex) => itemIndex === index ? value : item))} />
            ))}
          </ul>
        </Card>
      </div>
      <Card className="max-w-xl">
        <div className="flex items-center justify-between">
          <h2 className="font-semibold">Team</h2>
          <button type="button" className="rounded-full border border-[#e6dfd4] px-3 py-1 text-xs" onClick={() => setNotice('Sample only. No invite was sent.')}>Invite</button>
        </div>
        <ul className="mt-3 divide-y divide-[#f1ebe3] text-sm">
          <li className="flex justify-between py-2"><span>Yash</span><span className="text-[#6f6862]">Owner · full access</span></li>
          <li className="flex justify-between py-2"><span>[Ops manager]</span><span className="text-[#6f6862]">Bookings, deliveries, QC</span></li>
          <li className="flex justify-between py-2"><span>Ravi, Aman, Sunil</span><span className="text-[#6f6862]">Riders · own stops only</span></li>
        </ul>
      </Card>
    </Panel>
  );
}

function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return (
    <li className="flex items-center justify-between gap-3">
      <span>{label}</span>
      <button type="button" role="switch" aria-checked={checked} aria-label={label} onClick={() => onChange(!checked)} className={`relative h-6 w-11 rounded-full ${checked ? 'bg-[#8d234c]' : 'bg-[#e6dfd4]'}`}>
        <span className={`absolute top-0.5 size-5 rounded-full bg-white transition-all ${checked ? 'left-5' : 'left-0.5'}`} />
      </button>
    </li>
  );
}
