'use client';
import { useMemo, useState } from 'react';
import { BUSY, RENTING, RUNS } from '../../lib/panel-sample';
import { Card, Notice, Panel, Pill, SampleButton, Stat, TitleRow } from '../../components/panel';

export default function Overview() {
  const [query, setQuery] = useState('');
  const [notice, setNotice] = useState('');
  const needle = query.trim().toLowerCase();
  const runs = useMemo(
    () => RUNS.filter((row) => !needle || `${row.id} ${row.outfit} ${row.rider} ${row.area}`.toLowerCase().includes(needle)),
    [needle],
  );
  return (
    <Panel>
      <TitleRow title="Namaste, team OutfiX">
        <input
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search booking ID, outfit, seller code"
          aria-label="Search booking ID, outfit, seller code"
          className="h-10 w-64 rounded-xl border border-[#e6dfd4] bg-white px-3 text-sm"
        />
        <SampleButton dark onClick={() => setNotice('This sample screen does not create a live booking.')}>+ New booking</SampleButton>
      </TitleRow>
      {notice ? <Notice>{notice}</Notice> : null}
      <div className="grid gap-3 md:grid-cols-4">
        <Stat label="Bookings this month" value="48" hint="+11 vs October, same date" />
        <Stat label="Outfits with customers now" value="17" hint="1 return overdue" tone="alert" />
        <Stat label="Today's runs" value="6 drops · 4 pickups" hint="3 riders on shift" />
        <Stat label="Rent booked · November" value="₹1,86,400" hint="Tokens collected ₹28,140" tone="wine" />
      </div>
      <div className="grid gap-3 lg:grid-cols-[1.7fr_0.7fr]">
        <Card>
          <div className="mb-3 flex items-center justify-between">
            <h2 className="font-semibold">Today's deliveries & pickups</h2>
            <button type="button" className="text-sm text-[#8d234c]" onClick={() => setNotice('The runsheet is the Deliveries screen in this sample.')}>Open runsheet</button>
          </div>
          <table className="w-full text-left text-sm">
            <thead className="text-xs text-[#8d867e]">
              <tr>{['Slot', 'Run', 'Booking', 'Outfit', 'Area', 'Rider', 'Status'].map((head) => <th key={head} className="py-2 font-medium">{head}</th>)}</tr>
            </thead>
            <tbody>
              {runs.map((row) => (
                <tr key={row.id} className="border-t border-[#f1ebe3]">
                  <td className="py-2.5">{row.slot}</td>
                  <td>{row.run}</td>
                  <td>{row.id}</td>
                  <td>{row.outfit}</td>
                  <td>{row.area}</td>
                  <td>{row.rider}</td>
                  <td><Pill tone={row.tone}>{row.status}</Pill></td>
                </tr>
              ))}
            </tbody>
          </table>
          {runs.length === 0 ? <p className="pt-3 text-sm text-[#8d867e]">No sample runs match that search.</p> : null}
        </Card>
        <Card>
          <h2 className="mb-3 font-semibold">Needs attention</h2>
          <ul className="grid gap-2 text-sm">
            <li className="rounded-xl bg-[#f7f3ec] px-3 py-2"><b>3</b> New listings to approve<p className="text-xs text-[#8d867e]">Photos and price check</p></li>
            <li className="rounded-xl bg-[#f7f3ec] px-3 py-2"><b>2</b> Balance due by 9 Nov<p className="text-xs text-[#8d867e]">Send payment reminder</p></li>
            <li className="rounded-xl bg-[#fde8ee] px-3 py-2"><b>1</b> Return overdue<p className="text-xs text-[#a33b55]">OX-1030-0128 · deposit on hold</p></li>
            <li className="rounded-xl bg-[#f7f3ec] px-3 py-2"><b>1</b> Quality check pending<p className="text-xs text-[#8d867e]">Stain reported on returned dupatta</p></li>
          </ul>
        </Card>
      </div>
      <div className="grid gap-3 lg:grid-cols-[1.3fr_0.9fr]">
        <Card>
          <h2 className="mb-4 font-semibold">What's renting · November</h2>
          <ul className="grid gap-3">
            {RENTING.map((row) => (
              <li key={row.label} className="grid grid-cols-[140px_1fr_auto] items-center gap-3 text-sm">
                <span>{row.label}</span>
                <span className="h-2 overflow-hidden rounded-full bg-[#f3eee6]"><span className="block h-full rounded-full bg-[#8d234c]" style={{ width: `${(row.count / 18) * 100}%` }} /></span>
                <span className="text-[#6f6862]">{row.count} bookings</span>
              </li>
            ))}
          </ul>
        </Card>
        <Card>
          <h2 className="font-semibold">Busiest dates ahead</h2>
          <p className="mt-1 text-xs text-[#8d867e]">Outfits already booked for these event dates</p>
          <div className="mt-4 grid grid-cols-4 gap-2">
            {BUSY.map((day) => (
              <article key={day.date} className="rounded-xl bg-[#f7f3ec] px-2 py-3 text-center">
                <p className="text-xs text-[#8d867e]">{day.day}</p>
                <p className="mt-1 font-semibold">{day.date}</p>
                <p className="mt-1 text-xs text-[#6f6862]">{day.count}</p>
              </article>
            ))}
          </div>
          <button type="button" className="mt-4 text-sm text-[#8d234c]" onClick={() => setNotice('The booking cards are on the Bookings screen in this sample.')}>See booking calendar</button>
        </Card>
      </div>
      <article className="max-w-sm rounded-2xl bg-[#1c1917] p-4 text-sm text-[#f4efe8]">
        <h2 className="font-semibold">Booking rules</h2>
        <ul className="mt-2 space-y-1 text-xs leading-5 text-[#d9d1c8]">
          <li>Token 15% (min ₹299) ·</li>
          <li>Deposit = rent · Balance due 7 days before · Late fee 10% of rent/day, split 50-50 ·</li>
          <li>Delivery ₹100 below ₹2,000 ·</li>
          <li>Rent split: seller 30%, OutfiX 70%</li>
        </ul>
      </article>
    </Panel>
  );
}
