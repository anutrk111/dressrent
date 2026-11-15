'use client';
import { assignTask, listCleaningJobs, listStaff, listStaffTasks, listVisits } from '@dressrent/api-client';
import type { CleaningJob, StaffTask, StaffUser, Visit } from '@dressrent/api-client';
import { Button, Card, CardContent, CardHeader, CardTitle, Column, DataTable, DateTimeText, FormField, IdChip, Input, PageHeader, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

const KINDS = ['DELIVERY', 'PICKUP', 'COLLECTION', 'CLEANING', 'INSPECTION'] as const;

export default function Dispatch() {
  const [tasks, setTasks] = useState<StaffTask[] | null>(null);
  const [staff, setStaff] = useState<StaffUser[]>([]);
  const [jobs, setJobs] = useState<CleaningJob[] | null>(null);
  const [visits, setVisits] = useState<Visit[] | null>(null);
  const [error, setError] = useState('');
  const [form, setForm] = useState({ kind: 'DELIVERY', order_item_id: '', unit_id: '', visit_id: '', assigned_to: '' });
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => {
    setError('');
    void Promise.all([listStaffTasks(BFF, ''), listStaff(BFF, ''), listCleaningJobs(BFF, ''), listVisits(BFF, '')])
      .then(([t, s, j, v]) => { setTasks(t.tasks); setStaff(s.staff); setJobs(j.jobs); setVisits(v.visits); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const staffName = (id: string | null) => staff.find((s) => s.id === id)?.display_name ?? staff.find((s) => s.id === id)?.mobile ?? '—';
  const taskCols: Column<StaffTask>[] = [
    { key: 'kind', header: 'Kind', cell: (t) => <span className="font-medium">{t.kind}</span> },
    { key: 'state', header: 'State', cell: (t) => <StatusBadge state={t.state} /> },
    { key: 'assignee', header: 'Assignee', cell: (t) => staffName(t.assigned_to) },
    { key: 'item', header: 'Item', cell: (t) => t.order_item_id ? <IdChip value={t.order_item_id} /> : '—' },
    { key: 'unit', header: 'Unit', cell: (t) => t.unit_id ? <IdChip value={t.unit_id} /> : '—' },
    { key: 'created', header: 'Created', cell: (t) => <DateTimeText iso={t.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Dispatch" description="Assign work to field staff — pickers replace raw IDs." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="tasks">
        <TabsList><TabsTrigger value="tasks">Tasks</TabsTrigger><TabsTrigger value="assign">Assign task</TabsTrigger><TabsTrigger value="cleaning">Cleaning</TabsTrigger><TabsTrigger value="visits">Visits</TabsTrigger><TabsTrigger value="board">Rider board</TabsTrigger></TabsList>
        <TabsContent value="tasks">
          <DataTable columns={taskCols} rows={tasks} loading={tasks === null && !error} rowKey={(t) => t.id}
            empty={{ title: 'No staff tasks', hint: 'Assign work from the Assign tab.' }} />
        </TabsContent>
        <TabsContent value="assign">
          <Card className="max-w-lg"><CardHeader><CardTitle>New assignment</CardTitle></CardHeader>
            <CardContent className="grid gap-4">
              <FormField label="Task kind">
                <SelectRoot value={form.kind} onValueChange={(v) => setForm({ ...form, kind: v })}>
                  <SelectTrigger><SelectValue /></SelectTrigger>
                  <SelectContent>{KINDS.map((k) => <SelectItem key={k} value={k}>{k}</SelectItem>)}</SelectContent>
                </SelectRoot>
              </FormField>
              <FormField label="Assign to" hint="Only staff with role bindings appear">
                <SelectRoot value={form.assigned_to} onValueChange={(v) => setForm({ ...form, assigned_to: v })}>
                  <SelectTrigger><SelectValue placeholder="Pick staff member" /></SelectTrigger>
                  <SelectContent>{staff.map((s) => <SelectItem key={s.id} value={s.id}>{s.display_name ?? s.mobile}</SelectItem>)}</SelectContent>
                </SelectRoot>
              </FormField>
              <FormField label="Order item id" hint="Optional"><Input value={form.order_item_id} onChange={(e) => setForm({ ...form, order_item_id: e.target.value })} placeholder="uuid" /></FormField>
              <FormField label="Unit id" hint="Optional"><Input value={form.unit_id} onChange={(e) => setForm({ ...form, unit_id: e.target.value })} placeholder="uuid" /></FormField>
              <FormField label="Visit id" hint="Optional — group with a scheduled visit"><Input value={form.visit_id} onChange={(e) => setForm({ ...form, visit_id: e.target.value })} placeholder="uuid" /></FormField>
              <Button loading={busy} disabled={!form.assigned_to} onClick={() => {
                setBusy(true); setError('');
                void assignTask(BFF, '', {
                  kind: form.kind, assigned_to: form.assigned_to,
                  ...(form.order_item_id ? { order_item_id: form.order_item_id } : {}),
                  ...(form.unit_id ? { unit_id: form.unit_id } : {}),
                  ...(form.visit_id ? { visit_id: form.visit_id } : {}),
                }).then((r) => { toast.success(`Task ${r.task_id} assigned`); setForm({ kind: 'DELIVERY', order_item_id: '', unit_id: '', visit_id: '', assigned_to: '' }); load(); })
                  .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'))
                  .finally(() => setBusy(false));
              }}>Assign task</Button>
            </CardContent></Card>
        </TabsContent>
        <TabsContent value="cleaning">
          <DataTable rows={jobs} loading={jobs === null && !error} rowKey={(j) => j.id} columns={[
            { key: 'cleaner', header: 'Cleaner', cell: (j: CleaningJob) => <span className="font-medium">{j.cleaner_name}</span> },
            { key: 'items', header: 'Items', cell: (j) => j.items },
            { key: 'state', header: 'State', cell: (j) => <StatusBadge state={j.state} /> },
            { key: 'dispatched', header: 'Dispatched', cell: (j) => <DateTimeText iso={j.dispatched_at} /> },
            { key: 'returned', header: 'Returned', cell: (j) => <DateTimeText iso={j.returned_at} /> },
          ]} empty={{ title: 'No cleaning jobs' }} />
        </TabsContent>
        <TabsContent value="board">
          <RiderBoard tasks={tasks} staff={staff} error={error} />
        </TabsContent>
        <TabsContent value="visits">
          <DataTable rows={visits} loading={visits === null && !error} rowKey={(v) => v.id} columns={[
            { key: 'id', header: 'Visit', cell: (v: Visit) => <IdChip value={v.id} /> },
            { key: 'kind', header: 'Kind', cell: (v) => v.kind },
            { key: 'slot', header: 'Slot', cell: (v) => <IdChip value={v.slot_id} /> },
            { key: 'items', header: 'Items', cell: (v) => v.item_refcount },
            { key: 'state', header: 'State', cell: (v) => <StatusBadge state={v.state} /> },
          ]} empty={{ title: 'No scheduled visits' }} />
        </TabsContent>
      </TabsRoot>
    </>
  );
}

/** PDF P4 rider board — staff tasks grouped by assignee into columns.
 *  Exported separately so the page can render it as an extra tab. */
export function RiderBoard({ tasks, staff, error }: { tasks: StaffTask[] | null; staff: StaffUser[]; error: string }) {
  if (tasks === null) {
    return error
      ? <p role="alert" className="text-sm text-destructive">Could not load rider board: {error}</p>
      : <p className="text-sm text-muted-foreground">Loading rider board…</p>;
  }
  // Group by staff ID (not display name) so two staff sharing a name stay separate.
  const name = (id: string | null) => {
    if (!id) return 'Unassigned';
    const u = staff.find((s) => s.id === id);
    return u?.display_name ?? u?.mobile ?? 'Unknown staff';
  };
  const groups = new Map<string, StaffTask[]>();
  for (const t of tasks) {
    const k = t.assigned_to ?? 'unassigned';
    groups.set(k, [...(groups.get(k) ?? []), t]);
  }
  return (
    <div className="flex gap-4 overflow-x-auto pb-4">
      {[...groups.entries()].map(([who, list]) => (
        <div key={who} className="w-72 shrink-0">
          <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground">{name(who === 'unassigned' ? null : who)} · {list.length}</p>
          <div className="grid gap-2">
            {list.map((t) => (
              <Card key={t.id}><CardContent className="p-3">
                <div className="mb-1 flex items-center justify-between">
                  <span className="text-xs font-medium">{t.kind}</span>
                  <StatusBadge state={t.state} />
                </div>
                {t.order_item_id ? <p className="mb-1"><IdChip value={t.order_item_id} /></p> : null}
                <DateTimeText iso={t.created_at} />
              </CardContent></Card>
            ))}
          </div>
        </div>
      ))}
      {groups.size === 0 ? <p className="text-sm text-muted-foreground">No assigned tasks yet.</p> : null}
    </div>
  );
}
