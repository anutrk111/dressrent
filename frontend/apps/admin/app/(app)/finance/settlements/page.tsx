'use client';
import { listSettlements } from '@dressrent/api-client';
import type { SettlementItem } from '@dressrent/api-client';
import { Column, DataTable, DateTimeText, IdChip, MoneyText, PageHeader, StatusBadge } from '@dressrent/ui';
import { useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function Settlements() {
  const [rows, setRows] = useState<SettlementItem[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void listSettlements(BFF, '').then((r) => setRows(r.settlements)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const cols: Column<SettlementItem>[] = [
    { key: 'id', header: 'Settlement', cell: (r) => <IdChip value={r.id} /> },
    { key: 'item', header: 'Order item', cell: (r) => <IdChip value={r.order_item_id} /> },
    { key: 'owner', header: 'Owner', cell: (r) => <IdChip value={r.owner_id} /> },
    { key: 'oshare', header: 'Owner share', cell: (r) => <MoneyText paise={r.owner_share_paise} /> },
    { key: 'cshare', header: 'Company share', cell: (r) => <MoneyText paise={r.company_share_paise} /> },
    { key: 'deduct', header: 'Deductions', cell: (r) => <MoneyText paise={r.deductions_paise} /> },
    { key: 'payable', header: 'Owner payable', cell: (r) => <MoneyText paise={r.owner_payable_paise} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Settlements" description="Per-item settlement versions with share breakdown." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id} empty={{ title: 'No settlements yet' }} />
    </>
  );
}
