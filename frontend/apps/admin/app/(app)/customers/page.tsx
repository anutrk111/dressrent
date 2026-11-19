'use client';
import { useMemo, useState } from 'react';
import { CUSTOMERS, REVIEWS, SELLERS } from '../../../lib/panel-sample';
import { Card, Notice, Panel, Pill, SampleButton, Stat, TitleRow, WineButton } from '../../../components/panel';

export default function Customers() {
  const [query, setQuery] = useState('');
  const [reviews, setReviews] = useState(REVIEWS);
  const [notice, setNotice] = useState('');
  const needle = query.trim().toLowerCase();
  const customers = useMemo(
    () => CUSTOMERS.filter((row) => !needle || `${row.code} ${row.phone} ${row.area} ${row.latest}`.toLowerCase().includes(needle)),
    [needle],
  );
  const sellers = useMemo(
    () => SELLERS.filter((row) => !needle || `${row.name} ${row.code} ${row.phone} ${row.address}`.toLowerCase().includes(needle)),
    [needle],
  );
  return (
    <Panel>
      <TitleRow title="Customers & sellers">
        <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search C- / S- code, phone, area" aria-label="Search C- / S- code, phone, area" className="h-10 w-64 rounded-xl border border-[#e6dfd4] bg-white px-3 text-sm" />
        <SampleButton dark onClick={() => setNotice('Sample only. The list was not exported.')}>Export list</SampleButton>
      </TitleRow>
      {notice ? <Notice>{notice}</Notice> : null}
      <div className="grid gap-3 md:grid-cols-4">
        <Stat label="Customers" value="312" hint="+38 this month" />
        <Stat label="Rented again" value="66" hint="21% of customers" />
        <Stat label="Active sellers" value="23" hint="2 waiting for KYC" />
        <Stat label="Average outfit rating" value="4.7 / 5" hint="From 129 reviews" tone="wine" />
      </div>
      <Card>
        <div className="mb-2 flex items-center justify-between">
          <h2 className="font-semibold">Customers</h2>
          <button type="button" className="text-sm text-[#8d234c]" onClick={() => setNotice('This sample shows the five customers on screen.')}>View all 312</button>
        </div>
        <table className="w-full text-left text-sm">
          <thead className="text-xs text-[#8d867e]"><tr>{['Customer', 'Phone', 'Area', 'Bookings', 'Latest', 'Deposit held', 'Tag'].map((head) => <th key={head} className="py-2 font-medium">{head}</th>)}</tr></thead>
          <tbody>
            {customers.map((row) => (
              <tr key={row.code} className="border-t border-[#f1ebe3]">
                <td className="py-2.5">{row.code}</td>
                <td>{row.phone}</td>
                <td>{row.area}</td>
                <td>{row.bookings}</td>
                <td>{row.latest}</td>
                <td>{row.deposit}</td>
                <td><Pill tone={row.tone}>{row.tag}</Pill></td>
              </tr>
            ))}
          </tbody>
        </table>
        {customers.length === 0 ? <p className="pt-3 text-sm text-[#8d867e]">No sample customers match that search.</p> : null}
      </Card>
      <div className="grid gap-3 lg:grid-cols-[1.5fr_0.8fr]">
        <Card>
          <div className="mb-2 flex items-center justify-between">
            <h2 className="font-semibold">Sellers</h2>
            <button type="button" className="text-sm text-[#8d234c]" onClick={() => setNotice('Sample only. Payouts were not opened.')}>Payouts</button>
          </div>
          <table className="w-full text-left text-sm">
            <thead className="text-xs text-[#8d867e]"><tr>{['Seller', 'Phone', 'Pickup address', 'Joined', 'Listings'].map((head) => <th key={head} className="py-2 font-medium">{head}</th>)}</tr></thead>
            <tbody>
              {sellers.map((row) => (
                <tr key={row.code} className="border-t border-[#f1ebe3]">
                  <td className="py-2.5">{row.name}<br /><span className="text-[11px] text-[#8d867e]">{row.code}</span></td>
                  <td>{row.phone}</td>
                  <td>{row.address}</td>
                  <td>{row.joined}</td>
                  <td>{row.listings}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
        <Card>
          <h2 className="mb-3 font-semibold">Reviews to publish</h2>
          <ul className="grid gap-3">
            {reviews.map((review) => (
              <li key={review.code} className="rounded-xl bg-[#f7f3ec] p-3 text-sm">
                <div className="flex justify-between text-xs"><span>{review.code}</span><span className="text-[#c6a15a]">{review.stars}</span></div>
                <p className="mt-2">{review.text}</p>
                {review.extra ? <p className="mt-1 text-xs text-[#8d234c]">{review.extra}</p> : null}
                <div className="mt-3 flex gap-2">
                  <WineButton onClick={() => { setReviews((current) => current.filter((item) => item.code !== review.code)); setNotice('Hidden from this sample only. Nothing was published.'); }}>{review.action}</WineButton>
                  <SampleButton onClick={() => setReviews((current) => current.filter((item) => item.code !== review.code))}>Hide</SampleButton>
                </div>
              </li>
            ))}
            {reviews.length === 0 ? <li className="text-sm text-[#8d867e]">No sample reviews left on this screen.</li> : null}
          </ul>
        </Card>
      </div>
    </Panel>
  );
}
