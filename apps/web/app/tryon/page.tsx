'use client';
import { useRouter, useSearchParams } from 'next/navigation';
import { Suspense, useEffect, useRef, useState } from 'react';
import { getMe, getTryon, idemKeyFor, requestTryon, uploadMedia } from '@dressrent/api-client';
import { Button, Card, CardContent, CardDescription, CardHeader, CardTitle, CheckboxRoot, Label, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { BFF } from '../../lib/session';
import { SiteHeader } from '../../components/site-header';

function TryonInner() {
  const router = useRouter();
  const params = useSearchParams();
  const listingId = params.get('listing') ?? undefined;
  const fileRef = useRef<HTMLInputElement>(null);
  const [consent, setConsent] = useState(false);
  const [session, setSession] = useState<{ id: string; state: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => { void getMe(BFF, '').catch(() => router.replace('/login?next=/tryon')); }, [router]);
  useEffect(() => {
    if (!session || session.state !== 'QUEUED') return;
    const t = setInterval(() => {
      void getTryon(BFF, '', session.id).then((r) => setSession((s) => s ? { ...s, state: r.state } : s)).catch(() => {});
    }, 3000);
    return () => clearInterval(t);
  }, [session]);
  async function start(file: File) {
    setBusy(true); setError('');
    try {
      if (!file.size || file.size > 10 * 1024 * 1024) throw new Error('IMAGE_SIZE_INVALID');
      if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) throw new Error('IMAGE_TYPE_INVALID');
      const bytes = new Uint8Array(await file.arrayBuffer());
      const mediaId = await uploadMedia(BFF, '', 'TRYON_INPUT', bytes, file.type || 'image/jpeg');
      const s = await requestTryon(BFF, '', mediaId, listingId, idemKeyFor(`tryon:${mediaId}:${listingId}`));
      setSession({ id: s.session_id, state: s.state });
      toast.success('Try-on queued');
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { setBusy(false); if (fileRef.current) fileRef.current.value = ''; }
  }
  return (
    <Card className="mx-auto max-w-md"><CardHeader>
      <CardTitle>Virtual try-on</CardTitle>
      <CardDescription>Upload a photo to preview the garment. Photo retention is governed by the current policy; rendering requires an enabled provider.</CardDescription>
    </CardHeader>
      <CardContent className="grid gap-4">
        <div className="flex items-start gap-2 text-sm">
          <CheckboxRoot id="consent" checked={consent} onCheckedChange={(v) => setConsent(v === true)} />
          <Label htmlFor="consent" className="font-normal leading-snug">I consent to my photo being processed for virtual try-on under the current retention policy.</Label>
        </div>
        <input ref={fileRef} type="file" accept="image/*" className="hidden" aria-label="Upload photo for try-on" onChange={(e) => { const f = e.target.files?.[0]; if (f) void start(f); }} />
        <Button loading={busy} disabled={!consent} onClick={() => fileRef.current?.click()}>Upload photo</Button>
        {session ? <div className="flex items-center gap-2"><StatusBadge state={session.state === 'QUEUED' ? 'PROCESSING' : session.state} /><span className="text-xs text-muted-foreground">{session.state === 'QUEUED' ? 'Rendering…' : session.state === 'RENDERED' ? 'Result ready in your session' : session.state}</span></div> : null}
        {error ? <p role="alert" className="text-sm text-destructive">{error === 'FEATURE_DISABLED' ? 'Try-on is not enabled on this deployment.' : error === 'QUOTA_EXCEEDED' ? 'Try-on quota reached for your account.' : `Error: ${error}`}</p> : null}
      </CardContent></Card>
  );
}
export default function TryonPage() {
  return (
    <>
      <SiteHeader />
      <main className="mx-auto max-w-4xl px-4 py-10">
        <PageHeader title="Try-on" />
        <Suspense><TryonInner /></Suspense>
      </main>
    </>
  );
}
