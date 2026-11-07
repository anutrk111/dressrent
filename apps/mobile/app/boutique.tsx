// Boutique Partner workspace: business registration + member-scoped data.
import { useCallback, useEffect, useRef, useState } from 'react';
import { Pressable, ScrollView, Text, TextInput } from 'react-native';
import { assertLiveSession, getSessionGeneration, getToken, subscribe } from '../lib/session';
import { pickImage, startUpload, type Picked, type UploadHandle } from '../lib/nativeUpload';
import { acceptOffer, createPartnerApplication, myPartner } from '@dressrent/api-client';

const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const box = { padding: 16 } as const;
const sub = { fontWeight: '600' as const, marginTop: 8 };
const button = { borderWidth: 1, padding: 8, marginTop: 8 } as const;
const errText = { color: '#a00' } as const;
const input = { borderWidth: 1, padding: 8 } as const;

export default function Boutique() {
  const [, setTok] = useState(getToken());
  const [data, setData] = useState<Record<string, unknown> | null>(null);
  const [error, setError] = useState('');
  const [name, setName] = useState('');
  const [docs, setDocs] = useState<string[]>([]);
  const [progress, setProgress] = useState(0);
  const [busy, setBusy] = useState(false);
  const [submitted, setSubmitted] = useState(false);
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
    setSubmitted(false);
    setName('');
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

  async function addDoc() {
    const gen = getSessionGeneration();
    setError('');
    try {
      const p = await pickImage();
      assertLiveSession(gen);
      if (!p) return;
      setPending(p);
      const h = startUpload(API, getToken() ?? '', 'IDENTITY_DOCUMENT', p, (s, t) => {
        if (getSessionGeneration() === gen) setProgress(t > 0 ? s / t : 0);
      });
      taskRef.current = h;
      setTask(h);
      const id = await h.promise;
      assertLiveSession(gen);
      setDocs((d) => [...d, id]);
      setPending(null);
      setProgress(0);
    } catch (e) {
      if (getSessionGeneration() === gen) {
        setError(e instanceof Error ? e.message : 'UPLOAD_FAILED');
      }
    } finally {
      if (getSessionGeneration() === gen) {
        taskRef.current = null;
        setTask(null);
      }
    }
  }

  async function submit() {
    if (!name || docs.length === 0 || submitted) return;
    const gen = getSessionGeneration();
    setError('');
    try {
      await createPartnerApplication(API, getToken() ?? '', {
        kind: 'BOUTIQUE',
        boutique_name: name,
        documents: docs,
      });
      assertLiveSession(gen);
      setSubmitted(true);
      await load();
    } catch (e) {
      if (getSessionGeneration() === gen) {
        setError(e instanceof Error ? e.message : 'SUBMIT_FAILED');
      }
    }
  }

  return (
    <ScrollView contentContainerStyle={box}>
      <Text style={sub}>Boutique Partner</Text>
      {error ? <Text style={errText}>{error}</Text> : null}
      <TextInput
        style={input}
        placeholder="Boutique name"
        value={name}
        onChangeText={setName}
      />
      <Text style={sub}>Business documents ({docs.length})</Text>
      {docs.map((d) => (
        <Text key={d}>Finalized media: {d.slice(0, 8)}…</Text>
      ))}
      {pending ? <Text>Selected: {pending.fileName}</Text> : null}
      {progress > 0 && progress < 1 ? <Text>Uploading… {Math.round(progress * 100)}%</Text> : null}
      {task ? (
        <Pressable accessibilityRole="button" onPress={() => void task.cancel()}>
          <Text style={errText}>Cancel upload</Text>
        </Pressable>
      ) : null}
      <Pressable accessibilityRole="button" style={button} onPress={() => void addDoc()}>
        <Text>Add business document</Text>
      </Pressable>
      <Pressable
        accessibilityRole="button"
        style={button}
        onPress={() => void submit()}
        disabled={!name || docs.length === 0 || submitted}
      >
        <Text>{submitted ? 'Submitted' : 'Submit boutique application'}</Text>
      </Pressable>
      <Pressable accessibilityRole="button" onPress={() => void load()}>
        <Text>{busy ? 'Loading…' : 'Refresh partner data'}</Text>
      </Pressable>
      <PartnerView data={data} onAccept={async (id) => {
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

function PartnerView({ data, onAccept }: { data: Record<string, unknown> | null; onAccept: (offerId: string) => Promise<void> }) {
  const partner = (data?.partner ?? {}) as Record<string, unknown>;
  const apps = (partner?.applications as { id: string; state: string }[] | undefined) ?? [];
  const listings = (partner?.listings as { id: string; state?: string; publication_state?: string }[] | undefined) ?? [];
  const offers = (partner?.offers as { id: string; state: string; rent_paise: number; deposit_paise: number; owner_share_bps: number; min_commitment_days: number }[] | undefined) ?? [];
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
      <Text style={sub}>Offers</Text>
      {offers.map((o) => (
        <Pressable key={o.id} accessibilityRole="button" onPress={() => o.state === 'OPEN' && void onAccept(o.id)}>
          <Text>{`₹${o.rent_paise / 100} ₹${o.deposit_paise / 100} dep ${o.owner_share_bps / 100}% — ${o.state}${o.state === 'OPEN' ? ' (accept)' : ''}`}</Text>
        </Pressable>
      ))}
      <Text style={sub}>Payouts</Text>
      <Text>Available: {payable.funded_paise != null ? `₹${(payable.funded_paise / 100).toFixed(2)}` : '—'}</Text>
      <Text>Reserved: {payable.reserved_paise != null ? `₹${(payable.reserved_paise / 100).toFixed(2)}` : '—'}</Text>
      <Text>Paid out: {payable.completed_paise != null ? `₹${(payable.completed_paise / 100).toFixed(2)}` : '—'}</Text>
    </>
  );
}
