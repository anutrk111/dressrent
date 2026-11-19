'use client';
import { useState } from 'react';
import { LISTINGS, PAYOUTS } from '../../../lib/panel-sample';
import { Card, Notice, Panel, Pill, SampleButton, TitleRow, WineButton } from '../../../components/panel';

export default function Listings() {
  const [rows, setRows] = useState(LISTINGS.map((item) => ({ ...item, state: item.ask === 'photos' ? 'need-photos' : 'waiting' })));
  const [notice, setNotice] = useState('');
  return (
    <Panel>
      <TitleRow title="Listings & payouts">
        <SampleButton onClick={() => setNotice('All listings in this sample are the three cards below.')}>All listings</SampleButton>
        <SampleButton dark onClick={() => setNotice('This sample screen does not invite a seller.')}>Invite a seller</SampleButton>
      </TitleRow>
      {notice ? <Notice>{notice}</Notice> : null}
      <div className="flex items-center gap-2">
        <h2 className="font-semibold">Waiting for approval</h2>
        <span className="grid size-5 place-items-center rounded-full bg-[#e2b15a] text-[11px] font-semibold">3</span>
      </div>
      <div className="grid gap-3 lg:grid-cols-3">
        {rows.map((item) => (
          <Card key={item.name}>
            <div className="relative grid h-36 place-items-center rounded-xl bg-[repeating-linear-gradient(135deg,#f6f1e8_0_10px,#efe6d8_10px_20px)] text-xs text-[#8d867e]">
              Outfit photo
              <span className={`absolute right-2 bottom-2 ${item.photos.startsWith('1') ? 'text-[#a33b55]' : ''}`}>{item.photos}</span>
            </div>
            <p className="mt-3 text-[11px] text-[#8d867e]">{item.seller}</p>
            <h3 className="mt-1 font-semibold">{item.name}</h3>
            <dl className="mt-2 grid grid-cols-2 gap-y-1 text-xs">
              <dt>Rent (seller's price)</dt><dd className="text-right font-medium">{item.rent}</dd>
              <dt>Sale price</dt><dd className="text-right">{item.sale}</dd>
              <dt>Size</dt><dd className="text-right">{item.size}</dd>
              <dt>Alterations</dt><dd className="text-right">{item.alterations}</dd>
            </dl>
            <p className="mt-2 text-xs text-[#8d234c]">{item.state === 'approved' ? 'Approved on this screen' : item.state === 'changes' ? 'Changes asked on this screen' : ''}</p>
            <div className="mt-3 flex gap-2">
              <WineButton onClick={() => setRows((current) => current.map((row) => row.name === item.name ? { ...row, state: 'approved' } : row))}>Approve</WineButton>
              <SampleButton onClick={() => setRows((current) => current.map((row) => row.name === item.name ? { ...row, state: 'changes' } : row))}>{item.ask === 'photos' ? 'Ask for photos' : 'Ask for changes'}</SampleButton>
            </div>
          </Card>
        ))}
      </div>
      <Card>
        <div className="mb-1 flex items-center justify-between gap-3">
          <h2 className="font-semibold">Seller payouts · November</h2>
          <WineButton onClick={() => setNotice('Sample only. The two ready payouts were not sent.')}>Pay 2 ready sellers</WineButton>
        </div>
        <p className="mb-3 text-xs text-[#8d867e]">Payout = 30% of rent earned (OutfiX keeps 70%) + 50% of tokens from buyer cancellations + 50% of late fees</p>
        <table className="w-full text-left text-sm">
          <thead className="text-xs text-[#8d867e]">
            <tr>{['Seller', 'Live listings', 'Rentals', 'Rent earned', 'Token share', 'Seller payout', 'Status', ''].map((head) => <th key={head || 'link'} className="py-2 font-medium">{head}</th>)}</tr>
          </thead>
          <tbody>
            {PAYOUTS.map((row) => (
              <tr key={row.code} className="border-t border-[#f1ebe3]">
                <td className="py-2.5">{row.seller}<br /><span className="text-[11px] text-[#8d867e]">{row.code}</span></td>
                <td>{row.live}</td>
                <td>{row.rentals}</td>
                <td>{row.earned}</td>
                <td>{row.token}</td>
                <td className="font-medium">{row.payout}</td>
                <td><Pill tone={row.tone}>{row.status}</Pill></td>
                <td><button type="button" className="text-sm text-[#8d234c]" onClick={() => setNotice(`Sample only. ${row.seller}'s statement was not opened.`)}>{row.tone === 'pink' ? 'Review' : row.tone === 'gold' ? 'KYC' : 'Statement'}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>
    </Panel>
  );
}
