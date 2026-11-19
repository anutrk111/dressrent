'use client';
import { useEffect, useState } from 'react';
import { listListingRequests, type ListingRequest } from '@dressrent/api-client';
import { Card, Panel, TitleRow } from '../../../components/panel';
import { BFF } from '../../../lib/session';

export default function Products() {
  const [rows, setRows] = useState<ListingRequest[] | null>(null);
  useEffect(() => {
    let gone = false;
    void listListingRequests(BFF, '')
      .then((res) => { if (!gone) setRows(res.requests); })
      .catch(() => { if (!gone) setRows([]); });
    return () => { gone = true; };
  }, []);
  return (
    <Panel>
      <TitleRow title="Products" />
      {rows === null ? null : rows.length === 0 ? (
        <p className="text-sm text-[#8d867e]">No listing requests yet.</p>
      ) : (
        <div className="grid gap-3 sm:grid-cols-2">
          {rows.map((row) => (
            <Card key={row.id}>
              <p className="text-xs text-[#8d867e]">{row.city}</p>
              <h2 className="mt-1 text-xl font-semibold">{row.name}</h2>
              <p className="mt-2 text-sm">{row.outfit} · Size {row.size}</p>
              <p className="mt-1 text-sm text-[#6f6862]">{row.phone}</p>
              {row.email ? <p className="mt-1 text-sm text-[#6f6862]">{row.email}</p> : null}
              {row.note ? <p className="mt-3 text-sm text-[#6f6862]">{row.note}</p> : null}
              {row.photo_url ? (
                <img src={`${BFF}${row.photo_url}`} alt={row.outfit} className="mt-4 aspect-[4/5] w-full object-cover" />
              ) : null}
            </Card>
          ))}
        </div>
      )}
    </Panel>
  );
}
