// Individual Owner workspace: registration + document upload + submission.
import { useCallback, useEffect, useRef, useState } from 'react';
import { Pressable, ScrollView, Text } from 'react-native';
import { assertLiveSession, getSessionGeneration, getToken, subscribe } from '../lib/session';
import { pickImage, startUpload, type Picked, type UploadHandle } from '../lib/nativeUpload';
import { createPartnerApplication, myPartner } from '@dressrent/api-client';
const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const box = { padding: 16 } as const;
const sub = { fontWeight: '600' as const, marginTop: 8 };
const button = { borderWidth: 1, padding: 8, marginTop: 8 } as const;
const errText = { color: '#a00' } as const;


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
      <Text style={sub}>Individual Owner</Text>
      {error ? <Text style={errText}>{error}</Text> : null}
      <Text style={sub}>Application documents ({docs.length})</Text>
      {docs.map((d) => (
        <Text key={d}>Finalized media: {d.slice(0, 8)}…</Text>
      ))}
      {stage === 'uploading' ? (
        <Text>Uploading… {Math.round(progress * 100)}%</Text>
      ) : null}
      {pending ? <Text>Selected: {pending.fileName}</Text> : null}
      {stage === 'uploading' && task ? (
        <Pressable accessibilityRole="button" onPress={() => void task.cancel()}>
          <Text style={errText}>Cancel upload</Text>
        </Pressable>
      ) : null}
      <Pressable
        accessibilityRole="button"
        style={button}
        onPress={() => void addDocument()}
        disabled={stage === 'uploading' || stage === 'submitting'}
      >
        <Text>Add identity document</Text>
      </Pressable>
      <Pressable
        accessibilityRole="button"
        style={button}
        onPress={() => void submit()}
        disabled={docs.length === 0 || stage !== 'idle'}
      >
        <Text>{stage === 'submitted' ? 'Submitted' : 'Submit application'}</Text>
      </Pressable>
      <Pressable accessibilityRole="button" onPress={() => void load()}>
        <Text>{busy ? 'Loading…' : 'Refresh'}</Text>
      </Pressable>
      <PartnerView data={data} />
    </ScrollView>
  );
}

function PartnerView({ data }: { data: Record<string, unknown> | null }) {
  const partner = (data?.partner ?? {}) as Record<string, unknown>;
  const apps = (partner?.applications as { id: string; state: string }[] | undefined) ?? [];
  const listings = (partner?.listings as { id: string; state?: string; publication_state?: string }[] | undefined) ?? [];
  const payable = (partner?.payable ?? {}) as { funded_paise?: number; reserved_paise?: number; completed_paise?: number };
  return (
    <>
      <Text style={sub}>Applications</Text>
      {apps.map((a) => (
        <Text key={a.id}>{a.state}</Text>
      ))}
      <Text style={sub}>Listings</Text>
      {listings.map((l) => (
        <Text key={l.id}>{l.publication_state}</Text>
      ))}
      <Text style={sub}>Payouts</Text>
      <Text>Available: {payable.funded_paise != null ? `₹${(payable.funded_paise / 100).toFixed(2)}` : '—'}</Text>
      <Text>Reserved: {payable.reserved_paise != null ? `₹${(payable.reserved_paise / 100).toFixed(2)}` : '—'}</Text>
      <Text>Paid out: {payable.completed_paise != null ? `₹${(payable.completed_paise / 100).toFixed(2)}` : '—'}</Text>
    </>
  );
}
