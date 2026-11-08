'use client';
import { listStaff, listStaffTasks } from '@dressrent/api-client';
import type { StaffTask, StaffUser } from '@dressrent/api-client';
import { Badge, Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge } from '@dressrent/ui';
import { useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

const HANDOVER_KINDS = new Set(['DELIVERY', 'PICKUP', 'COLLECTION', 'CLEANING']);

export default function Custody() {
  const [tasks, setTasks] = useState<StaffTask[] | null>(null);
  const [staff, setStaff] = useState<StaffUser[]>([]);
  const [error, setError] = useState('');
  useEffect(() => {
    void Promise.all([listStaffTasks(BFF, ''), listStaff(BFF, '')])
      .then(([t, s]) => { setTasks(t.tasks.filter((x) => HANDOVER_KINDS.has(x.kind))); setStaff(s.staff); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const who = (id: string | null) => staff.find((s) => s.id === id)?.display_name ?? staff.find((s) => s.id === id)?.mobile ?? '—';
  const cols: Column<StaffTask>[] = [
    { key: 'kind', header: 'Handover', cell: (t) => <span className="font-medium">{t.kind}</span> },
    { key: 'state', header: 'State', cell: (t) => <StatusBadge state={t.state} /> },
    { key: 'assignee', header: 'Staff', cell: (t) => who(t.assigned_to) },
    { key: 'unit', header: 'Unit', cell: (t) => t.unit_id ? <IdChip value={t.unit_id} /> : '—' },
    { key: 'item', header: 'Order item', cell: (t) => t.order_item_id ? <IdChip value={t.order_item_id} /> : '—' },
    { key: 'otp', header: 'OTP', cell: (t) => t.state === 'IN_PROGRESS' ? <Badge variant="warning">pending</Badge> : <span className="text-xs text-muted-foreground">server-confirmed</span> },
    { key: 'created', header: 'Created', cell: (t) => <DateTimeText iso={t.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Custody handovers" description="Physical-unit custody transfers — OTP confirmation happens on the staff device and is server-attested." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={tasks} loading={tasks === null && !error} rowKey={(t) => t.id}
        empty={{ title: 'No handovers', hint: 'Delivery/pickup/collection/cleaning tasks appear here.' }} />
    </>
  );
}
