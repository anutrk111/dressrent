'use client';
import { getBookingPolicy, getMe, listAgreementVersions, listPolicyVersions, listRenewals, updateBookingPolicy } from '@dressrent/api-client';
import type { AgreementVersion, BookingPolicy, PolicyVersion, Renewal } from '@dressrent/api-client';
import { Badge, Button, Card, CardContent, CardHeader, CardTitle, Column, DataTable, DateTimeText, FormField, IdChip, Input, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function PolicyAgreements() {
  const [agreements, setAgreements] = useState<AgreementVersion[] | null>(null);
  const [versions, setVersions] = useState<PolicyVersion[] | null>(null);
  const [renewals, setRenewals] = useState<Renewal[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void Promise.all([listAgreementVersions(BFF, ''), listPolicyVersions(BFF, ''), listRenewals(BFF, '')])
      .then(([a, p, r]) => { setAgreements(a.agreements); setVersions(p.versions); setRenewals(r.renewals); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const agrCols: Column<AgreementVersion>[] = [
    { key: 'kind', header: 'Kind', cell: (a) => <span className="font-medium">{a.kind}</span> },
    { key: 'ver', header: 'Version', cell: (a) => <Badge variant="primary">{a.version}</Badge> },
    { key: 'id', header: 'Id', cell: (a) => <IdChip value={a.id} /> },
    { key: 'eff', header: 'Effective', cell: (a) => <DateTimeText iso={a.effective_at} /> },
  ];
  const polCols: Column<PolicyVersion>[] = [
    { key: 'key', header: 'Policy key', cell: (p) => <span className="font-mono text-xs font-medium">{p.policy_key}</span> },
    { key: 'rev', header: 'Rev', cell: (p) => p.revision },
    { key: 'scope', header: 'Scope', cell: (p) => <Badge variant="outline">{p.scope}</Badge> },
    { key: 'prov', header: 'Status', cell: (p) => p.provisional ? <Badge variant="warning">PROVISIONAL</Badge> : <Badge variant="success">CONFIRMED</Badge> },
    { key: 'eff', header: 'Effective', cell: (p) => <DateTimeText iso={p.effective_at} /> },
  ];
  const renCols: Column<Renewal>[] = [
    { key: 'commit', header: 'Commitment', cell: (r) => <IdChip value={r.commitment_id} /> },
    { key: 'actor', header: 'Requested by', cell: (r) => <IdChip value={r.actor_user_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'req', header: 'Requested', cell: (r) => <DateTimeText iso={r.requested_at} /> },
    { key: 'dec', header: 'Decided', cell: (r) => <DateTimeText iso={r.decided_at} /> },
  ];
  return (
    <>
      <PageHeader title="Policy & agreements" description="Accepted terms are immutable — provisional policy rows need a confirmed decision." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <BookingRulesCard />
      <TabsRoot defaultValue="agreements">
        <TabsList><TabsTrigger value="agreements">Agreement versions</TabsTrigger><TabsTrigger value="policies">Policy revisions</TabsTrigger><TabsTrigger value="renewals">Renewals</TabsTrigger></TabsList>
        <TabsContent value="agreements">
          <DataTable columns={agrCols} rows={agreements} loading={agreements === null && !error} rowKey={(a) => a.id}
            empty={{ title: 'No agreement versions' }} />
        </TabsContent>
        <TabsContent value="policies">
          <DataTable columns={polCols} rows={versions} loading={versions === null && !error} rowKey={(p) => p.id}
            empty={{ title: 'No policy revisions', hint: 'PROVISIONAL rows require a confirmed decision before they apply.' }} />
        </TabsContent>
        <TabsContent value="renewals">
          <DataTable columns={renCols} rows={renewals} loading={renewals === null && !error} rowKey={(r) => r.id}
            empty={{ title: 'No renewal requests', hint: 'Commitment renewals appear when suppliers request extensions.' }} />
        </TabsContent>
      </TabsRoot>
    </>
  );
}

/** PDF P6 booking & payment rules — bound to real /admin/booking-policy. */
function BookingRulesCard() {
  const [canEdit, setCanEdit] = useState(false);
  const [p, setP] = useState<BookingPolicy | null>(null);
  const [form, setForm] = useState({ hold_secs: '', horizon_days: '', min_lead_minutes: '', max_rental_days: '' });
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  useEffect(() => {
    void getMe(BFF, '').then((me) => setCanEdit(me.is_admin || me.permissions.includes('policy.manage'))).catch(() => {});
    void getBookingPolicy(BFF, '').then((r) => {
      setP(r.policy);
      setForm({
        hold_secs: String(r.policy.hold_secs), horizon_days: String(r.policy.horizon_days),
        min_lead_minutes: String(r.policy.min_lead_minutes),
        max_rental_days: r.policy.max_rental_days === null ? '' : String(r.policy.max_rental_days),
      });
    }).catch(() => setErr('booking policy unavailable'));
  }, []);
  return (
    <Card className="mb-6 max-w-2xl">
      <CardHeader><CardTitle className="text-sm">Booking rules</CardTitle></CardHeader>
      <CardContent className="grid gap-3 text-sm">
        {err ? <p className="text-xs text-destructive">{err}</p> : null}
        {!p && !err ? <p className="text-xs text-muted-foreground">Loading…</p> : null}
        {p ? (
          <>
            <div className="grid grid-cols-2 gap-3">
              <FormField label="Hold window (secs)"><Input disabled={!canEdit} value={form.hold_secs} onChange={(e) => setForm({ ...form, hold_secs: e.target.value })} /></FormField>
              <FormField label="Horizon (days)"><Input disabled={!canEdit} value={form.horizon_days} onChange={(e) => setForm({ ...form, horizon_days: e.target.value })} /></FormField>
              <FormField label="Min lead (minutes)"><Input disabled={!canEdit} value={form.min_lead_minutes} onChange={(e) => setForm({ ...form, min_lead_minutes: e.target.value })} /></FormField>
              <FormField label="Max rental (days, blank=none)"><Input disabled={!canEdit} value={form.max_rental_days} onChange={(e) => setForm({ ...form, max_rental_days: e.target.value })} /></FormField>
            </div>
            <p className="text-xs text-muted-foreground">
              revision {p.revision}{p.provisional ? ' · PROVISIONAL' : ''} — changes apply to new bookings only.
            </p>
            <div>{canEdit ? <Button size="sm" loading={busy} onClick={() => {
              setBusy(true); setErr('');
              void updateBookingPolicy(BFF, '', {
                hold_secs: Number(form.hold_secs), horizon_days: Number(form.horizon_days),
                min_lead_minutes: Number(form.min_lead_minutes),
                max_rental_days: form.max_rental_days.trim() === '' ? null : Number(form.max_rental_days),
              }).then((r) => { setP(r.policy); toast.success('Booking policy updated'); })
                .catch((e) => setErr(e instanceof Error ? e.message : 'FAILED — if this persists the policy revision may be stale; reload and retry'))
                .finally(() => setBusy(false));
            }}>Save changes</Button> : <p className="text-xs text-muted-foreground">Read-only — policy.manage required to edit.</p>}</div>
          </>
        ) : null}
      </CardContent>
    </Card>
  );
}
