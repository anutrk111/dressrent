'use client';
import { listLanding, rollbackLanding, saveLanding, setLandingStatus } from '@dressrent/api-client';
import type { LandingSection } from '@dressrent/api-client';
import { Badge, Button, Card, CardContent, CardHeader, CardTitle, DateTimeText, Input, StatusBadge } from '@dressrent/ui';
import Link from 'next/link';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

const KNOWN_KEYS = ['hero', 'announcement', 'featured_categories'];

export function LandingTab() {
  const [sections, setSections] = useState<LandingSection[] | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState('');
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const load = useCallback(() => {
    setError('');
    void listLanding(BFF, '').then((r) => setSections(r.sections)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => { load(); }, [load]);
  const act = async (key: string, fn: () => Promise<unknown>) => {
    setBusy(key); setError('');
    try { await fn(); load(); } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); } finally { setBusy(''); }
  };
  const save = (key: string, sec: LandingSection | undefined) => {
    let payload: Record<string, unknown> = {};
    try { payload = JSON.parse(drafts[key] ?? '{}'); } catch { setError('Invalid JSON payload'); return; }
    void act(key, () => saveLanding(BFF, '', key, payload, sec?.version ?? 0));
  };
  return (
    <div className="grid gap-4">
      <p className="text-sm text-muted-foreground">Homepage photos are changed in the <Link href="/content/landing" className="underline">photo editor</Link>.</p>
      {error ? <p role="alert" className="text-sm text-destructive">Error: {error}</p> : null}
      {sections === null ? <p className="text-sm text-muted-foreground">Loading landing sections…</p> : null}
      {sections !== null && sections.length === 0 ? (
        <p className="text-sm text-muted-foreground">No landing sections yet — create one below.</p>
      ) : null}
      {KNOWN_KEYS.map((key) => {
        const sec = sections?.find((s) => s.key === key);
        return (
          <Card key={key}>
            <CardHeader className="flex flex-row items-center justify-between">
              <CardTitle className="text-sm capitalize">{key.replace(/_/g, ' ')}</CardTitle>
              {sec ? <StatusBadge state={sec.status.toUpperCase()} /> : <Badge variant="outline">not created</Badge>}
            </CardHeader>
            <CardContent className="grid gap-2">
              <Input aria-label={`${key} payload JSON`} className="font-mono text-xs" placeholder='{"heading":"…"}' 
                value={drafts[key] ?? (sec ? JSON.stringify(sec.payload) : '')}
                onChange={(e) => setDrafts({ ...drafts, [key]: e.target.value })} />
              <div className="flex flex-wrap gap-2">
                <Button size="sm" variant="outline" disabled={busy === key} onClick={() => save(key, sec)}>Save draft</Button>
                {sec && sec.status !== 'published' ? <Button size="sm" disabled={busy === key} onClick={() => void act(key, () => setLandingStatus(BFF, '', key, 'published'))}>Publish</Button> : null}
                {sec && sec.status === 'published' ? <Button size="sm" variant="outline" disabled={busy === key} onClick={() => void act(key, () => setLandingStatus(BFF, '', key, 'unpublished'))}>Unpublish</Button> : null}
                {sec ? <Button size="sm" variant="outline" disabled={busy === key}
                  onClick={() => { const v = prompt('Rollback to version?'); if (v && sec) void act(key, () => rollbackLanding(BFF, '', key, parseInt(v, 10), 'admin rollback')); }}>Rollback…</Button> : null}
              </div>
              {sec ? <p className="text-xs text-muted-foreground">v{sec.version} · updated <DateTimeText iso={sec.updated_at} /></p> : null}
            </CardContent>
          </Card>
        );
      })}
      <p className="text-xs text-muted-foreground">Payload is JSON — hero: {"{heading, subheading, cta_label, cta_href, media_id}"} · announcement: {"{text}"} · featured_categories: {"{ids:[]}"}. Media must be a finalized upload. Published sections render on the public landing page.</p>
    </div>
  );
}
