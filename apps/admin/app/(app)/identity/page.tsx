'use client';
import { decideIdentity, listIdentitySubmissions } from '@dressrent/api-client';
import type { IdentitySubmission } from '@dressrent/api-client';
import { AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, AlertDialogFooter, Button, Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function IdentityReviews() {
  const [rows, setRows] = useState<IdentitySubmission[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void listIdentitySubmissions(BFF, '').then((r) => setRows(r.submissions)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const act = async (s: IdentitySubmission, decision: 'APPROVED' | 'REJECTED') => {
    try { await decideIdentity(BFF, '', s.id, decision); toast.success(`Submission ${decision.toLowerCase()}`); load(); }
    catch (e) { toast.error(e instanceof Error ? e.message : 'FAILED'); }
  };
  const cols: Column<IdentitySubmission>[] = [
    { key: 'user', header: 'User', cell: (s) => <IdChip value={s.user_id} /> },
    { key: 'purpose', header: 'Purpose', cell: (s) => s.purpose },
    { key: 'rev', header: 'Rev', cell: (s) => s.revision },
    { key: 'media', header: 'Document', cell: (s) => s.media_id
      ? <span className="text-xs text-muted-foreground">Restricted — opens in secure viewer (C3 viewer pending)</span>
      : '—' },
    { key: 'status', header: 'Status', cell: (s) => <StatusBadge state={s.status === 'PENDING_REVIEW' ? 'PENDING' : s.status} /> },
    { key: 'created', header: 'Submitted', cell: (s) => <DateTimeText iso={s.created_at} /> },
    { key: 'act', header: 'Review', cell: (s) => s.status === 'PENDING_REVIEW' ? (
      <div className="flex gap-1">
        {(['APPROVED', 'REJECTED'] as const).map((d) => (
          <AlertDialogRoot key={d}>
            <AlertDialogTrigger asChild><Button size="sm" variant={d === 'REJECTED' ? 'destructive' : 'secondary'}>{d === 'APPROVED' ? 'Approve' : 'Reject'}</Button></AlertDialogTrigger>
            <AlertDialogContent>
              <AlertDialogTitle>{d === 'APPROVED' ? 'Approve' : 'Reject'} identity submission?</AlertDialogTitle>
              <AlertDialogDescription>{d === 'APPROVED' ? 'Marks the customer/supplier verified for this purpose.' : 'Customer will be asked to resubmit.'}</AlertDialogDescription>
              <AlertDialogFooter>
                <AlertDialogCancel />
                <AlertDialogAction destructive={d === 'REJECTED'} onClick={() => void act(s, d)}>Confirm</AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialogRoot>
        ))}
      </div>
    ) : null },
  ];
  return (
    <>
      <PageHeader title="Identity reviews" description="Post-payment customer + supplier identity checks. Documents are never listed or cached." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(s) => s.id} empty={{ title: 'No submissions' }} />
    </>
  );
}
