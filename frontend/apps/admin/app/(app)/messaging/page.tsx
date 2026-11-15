'use client';
import { listNotifications, listNotificationTemplates } from '@dressrent/api-client';
import type { AdminNotification, NotificationTemplate } from '@dressrent/api-client';
import { Badge, Card, CardContent, Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function Messaging() {
  const [queue, setQueue] = useState<AdminNotification[] | null>(null);
  const [templates, setTemplates] = useState<NotificationTemplate[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void Promise.all([listNotifications(BFF, ''), listNotificationTemplates(BFF, '')])
      .then(([n, t]) => { setQueue(n.notifications); setTemplates(t.templates); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const qCols: Column<AdminNotification>[] = [
    { key: 'tpl', header: 'Template', cell: (n) => <span className="font-mono text-xs">{n.template_key}</span> },
    { key: 'channel', header: 'Channel', cell: (n) => <Badge variant={n.channel === 'WHATSAPP' ? 'success' : 'info'}>{n.channel}</Badge> },
    { key: 'recipient', header: 'Recipient', cell: (n) => <IdChip value={n.recipient_user_id} /> },
    { key: 'state', header: 'State', cell: (n) => <StatusBadge state={n.state} /> },
    { key: 'created', header: 'Queued', cell: (n) => <DateTimeText iso={n.created_at} /> },
    { key: 'sent', header: 'Sent', cell: (n) => <DateTimeText iso={n.sent_at} /> },
  ];
  // PDF P7: template cards — body/preview fields are NOT exposed by the
  // API (key/channel/active only), so editing/preview is unavailable.
  return (
    <>
      <PageHeader title="Messaging" description="Outbound queue — payloads never surface in lists (PII). Delivery/retry handled by the worker." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="queue">
        <TabsList><TabsTrigger value="queue">Queue</TabsTrigger><TabsTrigger value="templates">Templates</TabsTrigger></TabsList>
        <TabsContent value="queue">
          <DataTable columns={qCols} rows={queue} loading={queue === null && !error} rowKey={(n) => n.id}
            empty={{ title: 'Queue empty', hint: 'Notifications enqueue from domain events via the outbox.' }} />
        </TabsContent>
        <TabsContent value="templates">
          <p className="mb-3 text-xs text-muted-foreground">
            Template bodies and previews are not exposed by the API — editing, approval and activation
            are unavailable until authorized backend endpoints exist. List below is read-only.
          </p>
          <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
            {(templates ?? []).map((t) => (
              <Card key={t.id}>
                <CardContent className="p-4">
                  <div className="mb-2 flex items-center justify-between">
                    <span className="font-mono text-xs font-medium">{t.key}</span>
                    <Badge variant={t.channel === 'WHATSAPP' ? 'success' : 'info'}>{t.channel}</Badge>
                  </div>
                  <p className="text-xs text-muted-foreground">Preview unavailable — template body not exposed by API.</p>
                  <p className="mt-2">{t.active ? <Badge variant="success">ACTIVE</Badge> : <Badge variant="outline">OFF</Badge>}</p>
                </CardContent>
              </Card>
            ))}
          </div>
          {templates === null && !error ? <p className="text-sm text-muted-foreground">Loading templates…</p> : null}
          {templates !== null && templates.length === 0 ? <p className="text-sm text-muted-foreground">No templates.</p> : null}
        </TabsContent>
      </TabsRoot>
    </>
  );
}
