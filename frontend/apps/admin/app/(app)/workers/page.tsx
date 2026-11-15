'use client';
import { getWorkerHealth, getWorkerQueue, workerDlqRetry, workerPause, workerResume } from '@dressrent/api-client';
import type { WorkerHealth, WorkerQueueRow } from '@dressrent/api-client';
import { Badge, Button, Card, CardContent, CardHeader, CardTitle, DataTable, DateTimeText, IdChip, Input, PageHeader, StatusBadge } from '@dressrent/ui';
import type { Column } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

const SCOPES = ['outbox', 'scheduled', 'tryon_sweep'];

export default function Workers() {
  const [health, setHealth] = useState<WorkerHealth | null>(null);
  const [queue, setQueue] = useState<WorkerQueueRow[] | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState('');
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const load = useCallback(() => {
    setError('');
    void getWorkerHealth(BFF, '').then((r) => setHealth(r.health)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
    void getWorkerQueue(BFF, '', 'DEAD').then((r) => setQueue(r.items)).catch(() => setQueue([]));
  }, []);
  useEffect(() => { load(); }, [load]);
  const act = async (key: string, fn: () => Promise<unknown>) => {
    setBusy(key); setError('');
    try { await fn(); load(); } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); } finally { setBusy(''); }
  };
  const cols: Column<WorkerQueueRow>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-mono text-xs">{r.kind}</span> },
    { key: 'id', header: 'ID', cell: (r) => <IdChip value={r.id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'attempts', header: 'Attempts', cell: (r) => r.attempts },
    { key: 'age', header: 'Age', cell: (r) => `${Math.floor(r.age_seconds / 60)}m` },
    { key: 'error', header: 'Last error', cell: (r) => <span className="text-xs text-muted-foreground">{r.last_error ?? '—'}</span> },
    { key: 'retry', header: '', cell: (r) => (
      <span className="flex items-center gap-1">
        <Input aria-label="Retry reason" placeholder="reason" className="h-7 w-32 text-xs" value={reasons[r.id] ?? ''} onChange={(e) => setReasons({ ...reasons, [r.id]: e.target.value })} />
        <Button size="sm" variant="outline" disabled={busy === r.id || !(reasons[r.id] ?? '').trim()}
          onClick={() => void act(r.id, () => workerDlqRetry(BFF, '', r.id, reasons[r.id]!))}>Retry</Button>
      </span>
    )},
  ];
  const paused = (scope: string) => health?.controls.find(([s]) => s === scope)?.[1] ?? false;
  return (
    <>
      <PageHeader title="Worker controls" description="Heartbeat, queue depth, pause/resume scopes, dead-letter retry. Process start/stop is deployment-managed." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <div className="mb-4 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <Card><CardContent className="p-3 text-sm">Outbox pending <b>{health?.outbox_pending ?? '—'}</b> · processing {health?.outbox_processing ?? '—'} · dead {health?.outbox_dead ?? '—'}</CardContent></Card>
        <Card><CardContent className="p-3 text-sm">Scheduled pending <b>{health?.scheduled_pending ?? '—'}</b></CardContent></Card>
        <Card><CardContent className="p-3 text-sm">Oldest pending {health?.oldest_pending_at ? <DateTimeText iso={health.oldest_pending_at} /> : '—'}</CardContent></Card>
        <Card><CardContent className="p-3 text-sm">Workers {health?.heartbeats.length ?? 0} heartbeat{health?.heartbeats.length === 1 ? '' : 's'}</CardContent></Card>
        <Card><CardContent className="p-3 text-sm">Provider commands pending <b>{health?.provider_commands_pending ?? '—'}</b> · unknown <b>{health?.provider_commands_unknown ?? '—'}</b> · payment events {health?.payment_events_unprocessed ?? '—'}</CardContent></Card>
      </div>
      {health && health.alerts.length > 0 ? (
        <div className="mb-4 rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2" role="alert">
          <p className="text-sm font-medium text-destructive">Active alerts</p>
          <div className="mt-1 flex flex-wrap gap-2">
            {health.alerts.map((a) => <Badge key={a} variant="destructive">{a.replaceAll('_', ' ')}</Badge>)}
          </div>
        </div>
      ) : null}
      {health && health.heartbeats.length === 0 ? <p className="mb-4 text-sm text-muted-foreground">No worker detected — no heartbeat recorded yet.</p> : null}
      <Card className="mb-4">
        <CardHeader><CardTitle className="text-sm">Scopes</CardTitle></CardHeader>
        <CardContent className="grid gap-2">
          {SCOPES.map((scope) => (
            <div key={scope} className="flex items-center justify-between rounded-md border border-border p-3 text-sm">
              <span className="flex items-center gap-2"><Badge variant="outline">{scope}</Badge>{paused(scope) ? <StatusBadge state="PAUSED" /> : <span className="text-xs text-muted-foreground">running</span>}</span>
              <Button size="sm" variant={paused(scope) ? 'primary' : 'outline'} disabled={busy === scope}
                onClick={() => void act(scope, () => paused(scope) ? workerResume(BFF, '', scope) : workerPause(BFF, '', scope, reasons[`scope-${scope}`] ?? 'admin pause'))}>
                {paused(scope) ? 'Resume' : 'Pause'}
              </Button>
            </div>
          ))}
          <p className="text-xs text-muted-foreground">Pause requires a reason (edit per-scope reason field is on the API; UI uses default "admin pause" — reason captured server-side via audit).</p>
        </CardContent>
      </Card>
      <Card>
        <CardHeader><CardTitle className="text-sm">Dead letters</CardTitle></CardHeader>
        <CardContent>
          <DataTable columns={cols} rows={queue} loading={queue === null} rowKey={(r) => r.id}
            empty={{ title: 'No dead-letter items', hint: 'Failed outbox items land here after retries are exhausted.' }} />
        </CardContent>
      </Card>
    </>
  );
}
