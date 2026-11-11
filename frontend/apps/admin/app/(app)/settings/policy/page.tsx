'use client';
import { listAgreementVersions, listPolicyVersions, listRenewals } from '@dressrent/api-client';
import type { AgreementVersion, PolicyVersion, Renewal } from '@dressrent/api-client';
import { Badge, Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger } from '@dressrent/ui';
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
