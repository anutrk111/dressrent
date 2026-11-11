// Individual Owner workspace: registration + document upload + submission.
import { useCallback, useEffect, useRef, useState } from 'react';
import { cssInterop } from 'nativewind';
import { Pressable, ScrollView, Text } from 'react-native';
import { assertLiveSession, getSessionGeneration, getToken, subscribe } from '../lib/session';
import { attachmentIsCurrent } from '../lib/attachmentGuard';
import { canAcceptOffer, defaultTarget } from '../lib/offerGuard';
import { pickImage, startUpload, type Picked, type UploadHandle } from '../lib/nativeUpload';
import { acceptOffer, createPartnerApplication, myPartner, submitEvidence } from '@dressrent/api-client';
const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const Btn = cssInterop(Pressable, { className: 'style' });
const Txt = cssInterop(Text, { className: 'style' });
const box = undefined;
const sub = 'font-semibold mt-2';
const button = 'mt-2 rounded-md border border-border bg-secondary px-3 py-2';
const errText = 'text-destructive';
const input = 'rounded-md border border-input px-3 py-2 text-foreground';


type Stage = 'idle' | 'picking' | 'uploading' | 'submitting' | 'submitted';

export default function Owner() {
  const [, setTok] = useState(getToken());
  const [data, setData] = useState<Record<string, unknown> | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [stage, setStage] = useState<Stage>('idle');
  const [progress, setProgress] = useState(0);
  const [docs, setDocs] = useState<string[]>([]);
  const [pending, setPending] = useState<Picked | null>(null);
  const [task, setTask] = useState<UploadHandle | null>(null);

  const taskRef = useRef<UploadHandle | null>(null);
  const reset = useCallback(() => {
    void taskRef.current?.cancel();
    taskRef.current = null;
    setTask(null);
    setDocs([]);
    setPending(null);
    setProgress(0);
    setError('');
    setData(null);
    setStage('idle');
  }, []);

  const load = useCallback(async () => {
    const gen = getSessionGeneration();
    const tok = getToken();
    setBusy(true);
    try {
      const res = await myPartner(API, tok ?? '');
      // A stale response must not repopulate a new user's UI.
      if (getSessionGeneration() !== gen) return;
      setData(res as Record<string, unknown>);
      setError('');
    } catch (e) {
      if (getSessionGeneration() === gen) {
        setError(e instanceof Error ? e.message : 'FAILED');
      }
    } finally {
      if (getSessionGeneration() === gen) setBusy(false);
    }
  }, []);

  useEffect(() => {
    void load();
    // Account switch / logout: update token, drop all account-specific
    // state, cancel in-flight uploads via the stable ref, then reload.
    return subscribe(() => {
      setTok(getToken());
      reset();
      void load();
    });
  }, [load, reset]);

  async function addDocument() {
    const gen = getSessionGeneration();
    setError('');
    setStage('picking');
    try {
      const p = await pickImage();
      assertLiveSession(gen); // account switched while picker was open
      if (!p) {
        setStage('idle');
        return;
      }
      setPending(p);
      setStage('uploading');
      const h = startUpload(API, getToken() ?? '', 'IDENTITY_DOCUMENT', p, (s, t) => {
        if (getSessionGeneration() === gen) setProgress(t > 0 ? s / t : 0);
      });
      taskRef.current = h;
      setTask(h);
      const id = await h.promise; // finalized media id
      assertLiveSession(gen); // switched during upload/finalize
      setDocs((d) => [...d, id]);
      setStage('idle');
      setPending(null);
      setProgress(0);
    } catch (e) {
      // A stale handler may only touch UI while the session still matches.
      if (getSessionGeneration() === gen) {
        setError(e instanceof Error ? e.message : 'UPLOAD_FAILED');
        setStage('idle');
      }
    } finally {
      if (getSessionGeneration() === gen) {
        taskRef.current = null;
        setTask(null);
      }
    }
  }

  async function submit() {
    if (docs.length === 0 || stage === 'submitting' || stage === 'submitted') return;
    const gen = getSessionGeneration();
    setStage('submitting');
    setError('');
    try {
      await createPartnerApplication(API, getToken() ?? '', { kind: 'INDIVIDUAL', documents: docs });
      assertLiveSession(gen); // switched while submission was in flight
      setStage('submitted');
      await load();
    } catch (e) {
      // A stale handler may not move the new account's error/stage.
      if (getSessionGeneration() === gen) {
        setError(e instanceof Error ? e.message : 'SUBMIT_FAILED');
        setStage('idle');
      }
    }
  }


  return (
    <ScrollView contentContainerStyle={box}>
      <Txt className={sub}>Individual Owner</Txt>
      {error ? <Txt className={errText}>{error}</Txt> : null}
      <Txt className={sub}>Application documents ({docs.length})</Txt>
      {docs.map((d) => (
        <Txt key={d}>Finalized media: {d.slice(0, 8)}…</Txt>
      ))}
      {stage === 'uploading' ? (
        <Txt>Uploading… {Math.round(progress * 100)}%</Txt>
      ) : null}
      {pending ? <Txt>Selected: {pending.fileName}</Txt> : null}
      {stage === 'uploading' && task ? (
        <Btn accessibilityRole="button" onPress={() => void task.cancel()}>
          <Txt className={errText}>Cancel upload</Txt>
        </Btn>
      ) : null}
      <Btn
        accessibilityRole="button"
        className={button}
        onPress={() => void addDocument()}
        disabled={stage === 'uploading' || stage === 'submitting'}
      >
        <Txt>Add identity document</Txt>
      </Btn>
      <Btn
        accessibilityRole="button"
        className={button}
        onPress={() => void submit()}
        disabled={docs.length === 0 || stage !== 'idle'}
      >
        <Txt>{stage === 'submitted' ? 'Submitted' : 'Submit application'}</Txt>
      </Btn>
      <ResubmitBlock key={getSessionGeneration()} token={getToken() ?? ''} data={data} onDone={load} onError={setError} />
      <Btn accessibilityRole="button" onPress={() => void load()}>
        <Txt>{busy ? 'Loading…' : 'Refresh'}</Txt>
      </Btn>
      <PartnerView key={data === null ? 'none' : 'loaded'} data={data} onAccept={async (id) => {
        const gen = getSessionGeneration();
        try {
          await acceptOffer(API, getToken() ?? '', id);
          assertLiveSession(gen);
          await load();
        } catch (e) {
          if (getSessionGeneration() === gen) setError(e instanceof Error ? e.message : 'ACCEPT_FAILED');
        }
      }} />
    </ScrollView>
  );
}

/// NEEDS_INFORMATION listing applications get an evidence-resubmission
/// flow: pick images (reuse the verified adapter), submit, see state flip.
function ResubmitBlock({
  data, onDone, onError, token,
}: {
  data: Record<string, unknown> | null;
  onDone: () => Promise<void>;
  onError: (m: string) => void;
  token: string;
}) {
  const partner = (data?.partner ?? {}) as Record<string, unknown>;
  const apps = (partner?.listing_applications as { id: string; state: string; category: string; required_photos?: number }[] | undefined) ?? [];
  const open = apps.filter((a) => a.state === 'NEEDS_INFORMATION');
  const [evidence, setEvidence] = useState<string[]>([]);
  const [busy2, setBusy2] = useState(false);
  const [targetId, setTargetId] = useState('');
  const pendingRef = useRef<{ cancel: () => Promise<void> } | null>(null);
  const opRef = useRef(0);
  const targetRef = useRef('');
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      void pendingRef.current?.cancel();
      pendingRef.current = null;
      opRef.current += 1; // unmount invalidates in-flight uploads
    };
  }, []);
  const target = defaultTarget(apps, targetId) ?? ({} as never);
  useEffect(() => {
    if (target) targetRef.current = target.id;
  }, [target?.id]);
  if (open.length === 0) return null;
  const need = (target.required_photos as number | undefined) ?? 0;
  const add = async () => {
    const gen = getSessionGeneration();
    try {
      const p = await pickImage();
      assertLiveSession(gen);
      if (!p) return;
      const op = ++opRef.current;
      const h = startUpload(API, token, 'LISTING_EVIDENCE', p, () => {});
      pendingRef.current = h;
      const id = await h.promise;
      pendingRef.current = null;
      const captured = { gen, targetId: target.id, opId: op };
      // Live refs: session, currently-selected app and latest op id must
      // all still match before attaching.
      const now = { gen: getSessionGeneration(), targetId: targetRef.current, opId: opRef.current };
      if (!attachmentIsCurrent(captured, now)) throw new Error('SESSION_SUPERSEDED');
      if (mounted.current) setEvidence((e) => [...e, id]);
    } catch (e) {
      if (getSessionGeneration() === gen) onError(e instanceof Error ? e.message : 'UPLOAD_FAILED');
    }
  };
  const submit = async () => {
    const gen = getSessionGeneration();
    const targetNow = targetRef.current;
    setBusy2(true);
    try {
      if (targetRef.current !== targetNow) throw new Error('SESSION_SUPERSEDED');
      await submitEvidence(API, getToken() ?? '', targetNow || target.id, evidence);
      assertLiveSession(gen);
      setEvidence([]);
      await onDone();
    } catch (e) {
      if (getSessionGeneration() === gen) onError(e instanceof Error ? e.message : 'RESUBMIT_FAILED');
    } finally {
      if (getSessionGeneration() === gen) setBusy2(false);
    }
  };
  return (
    <>
      <Txt className={sub}>Evidence needed</Txt>
      {open.map((a) => (
        <Btn
          key={a.id}
          accessibilityRole="button"
          onPress={() => {
            void pendingRef.current?.cancel();
            pendingRef.current = null;
            opRef.current += 1; // invalidate in-flight uploads
            targetRef.current = a.id;
            setTargetId(a.id);
            setEvidence([]);
          }}
        >
          <Txt>{`${a.id === target.id ? '●' : '○'} ${a.category} — needs ${(a.required_photos as number | undefined) ?? '?'} photo(s)`}</Txt>
        </Btn>
      ))}
      <Txt>{evidence.length}/{need || '?'} image(s) ready</Txt>
      <Btn accessibilityRole="button" className={button} onPress={() => void add()}>
        <Txt>Add evidence photo</Txt>
      </Btn>
      <Btn
        accessibilityRole="button"
        className={button}
        onPress={() => void submit()}
        disabled={evidence.length < Math.max(need, 1) || busy2}
      >
        <Txt>{busy2 ? 'Submitting…' : `Resubmit evidence for ${target.category}`}</Txt>
      </Btn>
    </>
  );
}

function PartnerView({ data, onAccept }: { data: Record<string, unknown> | null; onAccept: (offerId: string) => Promise<void> }) {
  // Acknowledgment keyed to the exact offer + agreement identity —
  // a stale response or a different offer can't enable the checkbox.
  // Acknowledgment is keyed to {offer, agreement, version, body_hash} and
  // only enabled after that exact agreement fetched successfully.
  const [reviewed, setReviewed] = useState<Record<string, { agreementId: string; version: string; hash: string }>>({});
  const [agreement, setAgreement] = useState<{ key: string; text: string; hash: string } | null>(null);
  const fetchSeq = useRef(0);
  const loadAgreement = async (offerId: string, agreementId: string, version: string) => {
    const gen = getSessionGeneration();
    const seq = ++fetchSeq.current;
    const key = `${offerId}:${agreementId}:${version}`;
    setAgreement({ key, text: 'Loading agreement…', hash: '' });
    try {
      const { getAgreement } = await import('@dressrent/api-client');
      const a = await getAgreement(API, getToken() ?? '', agreementId);
      // Discard stale responses: newer fetch or account switch wins.
      if (getSessionGeneration() !== gen || seq !== fetchSeq.current) return;
      setAgreement({
        key,
        text: `Supplier Agreement v${version ?? a.version}\n\n${a.body}`,
        hash: a.body_hash,
      });
    } catch {
      if (getSessionGeneration() === gen && seq === fetchSeq.current) {
        setAgreement({ key, text: 'Failed to load agreement — try again', hash: '' });
      }
    }
  };
  const toggleReviewed = (o: { id: string; agreement_id: string; agreement_version: string }) => {
    const key = `${o.id}:${o.agreement_id}:${o.agreement_version}`;
    // Only after THIS offer's agreement fetched successfully (non-empty hash).
    if (!agreement || agreement.key !== key || !agreement.hash || !agreement.text.includes('Supplier Agreement')) return;
    setReviewed({
      ...reviewed,
      [o.id]: reviewed[o.id] ? undefined! : { agreementId: o.agreement_id, version: o.agreement_version, hash: agreement.hash },
    });
  };
  // Acceptance is eligible only when the stored acknowledgment matches the
  // currently displayed agreement's exact identity (id + version + hash).
  const eligible = (o: { id: string; agreement_id: string; agreement_version: string }) =>
    canAcceptOffer(reviewed[o.id], agreement, o);
  const partner = (data?.partner ?? {}) as Record<string, unknown>;
  const apps = (partner?.applications as { id: string; state: string }[] | undefined) ?? [];
  const listings = (partner?.listings as { id: string; state?: string; publication_state?: string }[] | undefined) ?? [];
  const offers = (partner?.offers as { id: string; state: string; rent_paise: number; deposit_paise: number; owner_share_bps: number; daily_late_paise: number; min_commitment_days: number; agreement_id: string; agreement_version: string; can_accept: boolean; expires_at: string }[] | undefined) ?? [];
  const payable = (partner?.payable ?? {}) as { funded_paise?: number; reserved_paise?: number; completed_paise?: number };
  return (
    <>
      <Txt className={sub}>Applications</Txt>
      {apps.map((a) => (
        <Txt key={a.id}>{a.state}</Txt>
      ))}
      <Txt className={sub}>Listings</Txt>
      {listings.map((l) => (
        <Txt key={l.id}>{l.publication_state}</Txt>
      ))}
      <Txt className={sub}>Offers</Txt>
      {offers.map((o) => (
        <Btn key={o.id} accessibilityRole="button" disabled={o.can_accept !== true || o.state !== 'OPEN' || !eligible(o)} onPress={() => void onAccept(o.id)}>
          <Txt>{`₹${o.rent_paise / 100}/rent ₹${o.deposit_paise / 100}/dep ${o.owner_share_bps / 100}% share ${o.min_commitment_days}d late ₹${o.daily_late_paise / 100}/d agmt v${o.agreement_version ?? '?'} exp ${o.expires_at?.slice(0, 10)} — ${o.state}`}</Txt>
          {o.can_accept === true && o.state === 'OPEN' ? (
            <>
              <Txt onPress={() => void loadAgreement(o.id, o.agreement_id, o.agreement_version)}>{`agreement v${o.agreement_version ?? '?'} — tap to read`}</Txt>
              <Txt onPress={() => toggleReviewed(o)}>{`${reviewed[o.id] ? '[x]' : '[ ]'} I read agreement v${o.agreement_version ?? '?'} and accept these terms`}</Txt>
            </>
          ) : null}
        </Btn>
      ))}
      {agreement ? <Txt className={input}>{agreement.text}</Txt> : null}
      <Txt className={sub}>Payouts</Txt>
      <Txt>Available: {payable.funded_paise != null ? `₹${(payable.funded_paise / 100).toFixed(2)}` : '—'}</Txt>
      <Txt>Reserved: {payable.reserved_paise != null ? `₹${(payable.reserved_paise / 100).toFixed(2)}` : '—'}</Txt>
      <Txt>Paid out: {payable.completed_paise != null ? `₹${(payable.completed_paise / 100).toFixed(2)}` : '—'}</Txt>
    </>
  );
}
