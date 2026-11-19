'use client';
import { useState } from 'react';
import { RIDERS, SLOTS } from '../../../lib/panel-sample';
import { Card, Notice, Panel, Pill, SampleButton, Stat, TitleRow } from '../../../components/panel';

const CHECKS = [
  'Customer shares 4-digit OTP from WhatsApp',
  'Photo of outfit in OutfiX box, tag visible',
  'Items counted: outfit, dupatta, accessories, hanger cover',
  'On pickup: check for stains, tears, missing pieces',
  'Balance must be paid before drop. No cash collection by riders',
];

export default function Deliveries() {
  const [notice, setNotice] = useState('');
  const [calling, setCalling] = useState('');
  return (
    <Panel>
      <TitleRow title="Deliveries & pickups">
        <SampleButton onClick={() => setNotice('Sample only. No runsheet was printed.')}>Print runsheet</SampleButton>
        <SampleButton dark onClick={() => setNotice('Sample only. Stops were not reassigned.')}>Assign stops</SampleButton>
      </TitleRow>
      {notice ? <Notice>{notice}</Notice> : null}
      <div className="grid gap-3 md:grid-cols-4">
        <Stat label="Drops today" value="6" hint="1 delivered · 1 on the way · 4 to go" />
        <Stat label="Pickups today" value="4" hint="1 collected · 1 overdue" tone="alert" />
        <Stat label="On-time this week" value="31 / 33" hint="2 late, both pickups" />
        <Stat label="Deposits to refund" value="₹5,600" hint="After QC of today's pickups" tone="wine" />
      </div>
      <div className="grid gap-3 lg:grid-cols-3">
        {RIDERS.map((rider) => (
          <Card key={rider.name}>
            <div className="mb-3 flex items-start justify-between">
              <div className="flex items-center gap-2">
                <span className="grid size-8 place-items-center rounded-full bg-[#f7e7ee] text-sm font-semibold text-[#8d234c]">{rider.initial}</span>
                <div>
                  <p className="font-semibold">{rider.name}</p>
                  <p className="text-xs text-[#8d867e]">{rider.meta}</p>
                </div>
              </div>
              <button type="button" className="text-sm text-[#8d234c]" onClick={() => setCalling(rider.name)}>{calling === rider.name ? 'Calling…' : 'Call'}</button>
            </div>
            <div className="mb-3 h-1 rounded-full bg-[#f3eee6]"><div className="h-full w-1/3 rounded-full bg-[#8d234c]" /></div>
            <ul className="grid gap-2">
              {rider.stops.map((stop) => (
                <li key={stop.id} className={`rounded-xl p-3 text-sm ${stop.tone === 'pink' ? 'bg-[#fde8ee]' : 'bg-[#f7f3ec]'}`}>
                  <div className="flex justify-between gap-2 text-xs"><span>{stop.time}</span><Pill tone={stop.tone === 'gold' ? 'gold' : stop.tone === 'pink' ? 'pink' : 'plain'}>{stop.state}</Pill></div>
                  <p className="mt-1 font-medium">{stop.id}</p>
                  <p className="text-xs text-[#6f6862]">{stop.note}</p>
                </li>
              ))}
            </ul>
          </Card>
        ))}
      </div>
      <div className="grid gap-3 lg:grid-cols-2">
        <Card>
          <h2 className="font-semibold">Rider handover checklist</h2>
          <p className="mt-1 text-xs text-[#8d867e]">Every drop and pickup needs these before the stop can close</p>
          <ol className="mt-3 list-decimal space-y-1 pl-5 text-sm">
            {CHECKS.map((item) => <li key={item}>{item}</li>)}
          </ol>
        </Card>
        <Card>
          <h2 className="mb-3 font-semibold">Slots this week</h2>
          <table className="w-full text-left text-sm">
            <thead className="text-xs text-[#8d867e]"><tr>{['Slot', 'Sat', 'Sun', 'Mon', 'Tue'].map((head) => <th key={head} className="py-2 font-medium">{head}</th>)}</tr></thead>
            <tbody>
              {SLOTS.map((row) => (
                <tr key={row.slot} className="border-t border-[#f1ebe3]">
                  <td className="py-2">{row.slot}</td>
                  <td>{row.sat}</td>
                  <td className={row.sun.includes('full') ? 'text-[#a33b55]' : ''}>{row.sun}</td>
                  <td>{row.mon}</td>
                  <td>{row.tue}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      </div>
    </Panel>
  );
}
