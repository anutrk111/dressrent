'use client';
import { createSlotTemplate, getBookingPolicy, listCities, listPincodes, listSlotInstances, listSlotTemplates, setPincode, setSlotCapacity, setSlotTemplateActive, updateBookingPolicy } from '@dressrent/api-client';
import type { AdminCity, BookingPolicy, Pincode, SlotInstance, SlotTemplate } from '@dressrent/api-client';
import { Badge, Button, Card, CardContent, CardDescription, CardHeader, CardTitle, DataTable, DateTimeText, FormField, Input, PageHeader, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, SwitchRoot, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function Planning() {
  const [cities, setCities] = useState<AdminCity[]>([]);
  const [pincodes, setPincodes] = useState<Pincode[] | null>(null);
  const [templates, setTemplates] = useState<SlotTemplate[] | null>(null);
  const [instances, setInstances] = useState<SlotInstance[] | null>(null);
  const [policy, setPolicy] = useState<BookingPolicy | null>(null);
  const [error, setError] = useState('');
  const [pin, setPin] = useState('');
  const [pinCity, setPinCity] = useState('');
  const [tpl, setTpl] = useState({ city_id: '', kind: 'DELIVERY', start: '09:00', end: '12:00' });
  const [cap, setCap] = useState({ id: '', capacity: '' });
  const load = useCallback(() => {
    setError('');
    void Promise.all([listCities(BFF, ''), listPincodes(BFF, ''), listSlotTemplates(BFF, ''), listSlotInstances(BFF, ''), getBookingPolicy(BFF, '')])
      .then(([c, p, t, s, pol]) => { setCities(c.cities); setPincodes(p.pincodes); setTemplates(t.templates); setInstances(s.instances); setPolicy(pol.policy); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const run = (fn: () => Promise<unknown>, ok: string) => {
    void fn().then(() => { toast.success(ok); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'));
  };
  return (
    <>
      <PageHeader title="Planning" description="Serviceability, slot templates, capacity and booking policy — all server-driven." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="capacity">
        <TabsList><TabsTrigger value="capacity">Slot capacity</TabsTrigger><TabsTrigger value="templates">Templates</TabsTrigger><TabsTrigger value="pincodes">Pincodes</TabsTrigger><TabsTrigger value="policy">Policy</TabsTrigger></TabsList>
        <TabsContent value="capacity">
          <div className="grid gap-6 xl:grid-cols-[1fr_360px]">
            <DataTable rows={instances} loading={instances === null && !error} rowKey={(s) => s.id} columns={[
              { key: 'city', header: 'City', cell: (s: SlotInstance) => s.city_name },
              { key: 'kind', header: 'Kind', cell: (s) => s.kind },
              { key: 'window', header: 'Window', cell: (s) => <span className="text-xs"><DateTimeText iso={s.start_at} /> – <DateTimeText iso={s.end_at} /></span> },
              { key: 'cap', header: 'Capacity', cell: (s) => s.capacity },
              { key: 'res', header: 'Reserved', cell: (s) => s.reserved_count },
              { key: 'conf', header: 'Confirmed', cell: (s) => s.confirmed_count },
              { key: 'free', header: 'Free', cell: (s) => <Badge variant={s.capacity - s.reserved_count - s.confirmed_count > 0 ? 'success' : 'destructive'}>{s.capacity - s.reserved_count - s.confirmed_count}</Badge> },
            ]} empty={{ title: 'No upcoming slots' }} />
            <Card><CardHeader><CardTitle>Adjust capacity</CardTitle><CardDescription>Capacity must cover existing reservations.</CardDescription></CardHeader>
              <CardContent className="grid gap-4">
                <FormField label="Slot"><SelectRoot value={cap.id} onValueChange={(v) => setCap({ ...cap, id: v })}><SelectTrigger><SelectValue placeholder="Pick upcoming slot" /></SelectTrigger>
                  <SelectContent>{instances?.slice(0, 50).map((s) => <SelectItem key={s.id} value={s.id}>{s.city_name} · {s.kind} · {new Date(s.start_at).toLocaleString('en-IN', { dateStyle: 'short', timeStyle: 'short' })}</SelectItem>)}</SelectContent></SelectRoot></FormField>
                <FormField label="Capacity"><Input inputMode="numeric" value={cap.capacity} onChange={(e) => setCap({ ...cap, capacity: e.target.value })} /></FormField>
                <Button disabled={!cap.id || !cap.capacity} onClick={() => run(() => setSlotCapacity(BFF, '', cap.id, Number(cap.capacity)), 'Capacity updated')}>Update</Button>
              </CardContent></Card>
          </div>
        </TabsContent>
        <TabsContent value="templates">
          <div className="grid gap-6 xl:grid-cols-[1fr_360px]">
            <DataTable rows={templates} loading={templates === null && !error} rowKey={(t) => t.id} columns={[
              { key: 'city', header: 'City', cell: (t: SlotTemplate) => t.city_name },
              { key: 'kind', header: 'Kind', cell: (t) => t.kind },
              { key: 'window', header: 'Window', cell: (t) => `${t.start_time.slice(0, 5)} – ${t.end_time.slice(0, 5)}` },
              { key: 'active', header: 'Active', cell: (t) => <SwitchRoot checked={t.active} onCheckedChange={(v) => run(() => setSlotTemplateActive(BFF, '', t.id, v), `Template ${v ? 'enabled' : 'disabled'}`)} /> },
            ]} empty={{ title: 'No templates' }} />
            <Card><CardHeader><CardTitle>New template</CardTitle></CardHeader>
              <CardContent className="grid gap-4">
                <FormField label="City"><SelectRoot value={tpl.city_id} onValueChange={(v) => setTpl({ ...tpl, city_id: v })}><SelectTrigger><SelectValue placeholder="Pick city" /></SelectTrigger>
                  <SelectContent>{cities.filter((c) => c.active).map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}</SelectContent></SelectRoot></FormField>
                <FormField label="Kind"><SelectRoot value={tpl.kind} onValueChange={(v) => setTpl({ ...tpl, kind: v })}><SelectTrigger><SelectValue /></SelectTrigger>
                  <SelectContent><SelectItem value="DELIVERY">DELIVERY</SelectItem><SelectItem value="PICKUP">PICKUP</SelectItem></SelectContent></SelectRoot></FormField>
                <div className="grid grid-cols-2 gap-3">
                  <FormField label="Start"><Input value={tpl.start} onChange={(e) => setTpl({ ...tpl, start: e.target.value })} placeholder="09:00" /></FormField>
                  <FormField label="End"><Input value={tpl.end} onChange={(e) => setTpl({ ...tpl, end: e.target.value })} placeholder="12:00" /></FormField>
                </div>
                <Button disabled={!tpl.city_id} onClick={() => run(() => createSlotTemplate(BFF, '', { city_id: tpl.city_id, kind: tpl.kind, start_time: tpl.start, end_time: tpl.end }), 'Template created')}>Create</Button>
              </CardContent></Card>
          </div>
        </TabsContent>
        <TabsContent value="pincodes">
          <div className="grid gap-6 xl:grid-cols-[1fr_360px]">
            <DataTable rows={pincodes} loading={pincodes === null && !error} rowKey={(p) => p.id} columns={[
              { key: 'city', header: 'City', cell: (p: Pincode) => p.city_name },
              { key: 'pin', header: 'Pincode', cell: (p) => <span className="font-mono text-xs">{p.pincode}</span> },
              { key: 'active', header: 'Status', cell: (p) => p.active ? <Badge variant="success">ACTIVE</Badge> : <Badge variant="outline">OFF</Badge> },
            ]} empty={{ title: 'No serviceable pincodes' }} />
            <Card><CardHeader><CardTitle>Add pincode</CardTitle><CardDescription>Deactivation uses the same endpoint with active=false.</CardDescription></CardHeader>
              <CardContent className="grid gap-4">
                <FormField label="City"><SelectRoot value={pinCity} onValueChange={setPinCity}><SelectTrigger><SelectValue placeholder="Pick city" /></SelectTrigger>
                  <SelectContent>{cities.filter((c) => c.active).map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}</SelectContent></SelectRoot></FormField>
                <FormField label="Pincode"><Input inputMode="numeric" maxLength={6} value={pin} onChange={(e) => setPin(e.target.value)} placeholder="492001" /></FormField>
                <div className="flex gap-2">
                  <Button disabled={!pinCity || pin.length !== 6} onClick={() => run(() => setPincode(BFF, '', pin, true, pinCity), 'Pincode added')}>Enable</Button>
                  <Button variant="secondary" disabled={!pinCity || pin.length !== 6} onClick={() => run(() => setPincode(BFF, '', pin, false, pinCity), 'Pincode disabled')}>Disable</Button>
                </div>
              </CardContent></Card>
          </div>
        </TabsContent>
        <TabsContent value="policy">
          {policy ? (
            <Card className="max-w-lg"><CardHeader><CardTitle>Booking policy</CardTitle><CardDescription>Revision {policy.revision} — changes create a new revision.</CardDescription></CardHeader>
              <CardContent className="grid gap-4">
                <FormField label="Hold duration (seconds)" hint="Checkout hold expiry window">
                  <Input inputMode="numeric" defaultValue={policy.hold_secs} onBlur={(e) => run(() => updateBookingPolicy(BFF, '', { hold_secs: Number(e.target.value) }), 'Policy updated')} />
                </FormField>
                <FormField label="Horizon (days)" hint="How far ahead slots are generated">
                  <Input inputMode="numeric" defaultValue={policy.horizon_days} onBlur={(e) => run(() => updateBookingPolicy(BFF, '', { horizon_days: Number(e.target.value) }), 'Policy updated')} />
                </FormField>
                <FormField label="Min lead (minutes)">
                  <Input inputMode="numeric" defaultValue={policy.min_lead_minutes} onBlur={(e) => run(() => updateBookingPolicy(BFF, '', { min_lead_minutes: Number(e.target.value) }), 'Policy updated')} />
                </FormField>
                <FormField label="Max rental days">
                  <Input inputMode="numeric" defaultValue={policy.max_rental_days ?? ''} onBlur={(e) => run(() => updateBookingPolicy(BFF, '', { max_rental_days: e.target.value ? Number(e.target.value) : null }), 'Policy updated')} />
                </FormField>
              </CardContent></Card>
          ) : <p className="text-sm text-muted-foreground">Loading policy…</p>}
        </TabsContent>
      </TabsRoot>
    </>
  );
}
