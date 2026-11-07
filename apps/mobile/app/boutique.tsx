// Boutique Partner workspace: business registration + member-scoped data.
import { useCallback, useEffect, useState } from 'react';
import { Pressable, ScrollView, Text, TextInput } from 'react-native';
import { getSessionGeneration, getToken, subscribe } from '../lib/session';
import { pickImage, startUpload, type Picked, type UploadHandle } from '../lib/nativeUpload';
import { createPartnerApplication, myPartner } from '@dressrent/api-client';

const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const box = { padding: 16 } as const;
const sub = { fontWeight: '600' as const, marginTop: 8 };
const button = { borderWidth: 1, padding: 8, marginTop: 8 } as const;
const errText = { color: '#a00' } as const;
const input = { borderWidth: 1, padding: 8 } as const;

export default function Boutique() {
  const [token] = useState(getToken());
  const [data, setData] = useState<Record<string, unknown> | null>(null);
  const [error, setError] = useState('');
  const [name, setName] = useState('');
  const [docs, setDocs] = useState<string[]>([]);
  const [progress, setProgress] = useState(0);
  const [busy, setBusy] = useState(false);
  const [submitted, setSubmitted] = useState(false);
  const [pending, setPending] = useState<Picked | null>(null);
  const [task, setTask] = useState<UploadHandle | null>(null);

  const load = useCallback(async () => {
    setError('');
    setBusy(true);
    try {
      setData(await myPartner(API, token ?? ''));
    } catch (e) {
      setError(e instanceof Error ? e.message : 'FAILED');
    } finally {
      setBusy(false);
    }
  }, [token]);

  useEffect(() => {
    void load();
    // Account switch / logout: drop pending uploads and doc ids, reload.
    return subscribe(() => {
      setDocs([]);
      setPending(null);
      void task?.cancel();
      setTask(null);
      void load();
    });
  }, [load, task]);

  async function addDoc() {
    setError('');
    try {
      const p = await pickImage();
      if (!p) return;
      setPending(p);
      const h = startUpload(API, token ?? '', 'IDENTITY_DOCUMENT', p, (s, t) =>
        setProgress(t > 0 ? s / t : 0),
      );
      setTask(h);
      const id = await h.promise;
      setDocs((d) => [...d, id]);
      setPending(null);
      setProgress(0);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'UPLOAD_FAILED');
    } finally {
      setTask(null);
    }
  }

  async function submit() {
    if (!name || docs.length === 0 || submitted) return;
    const gen = getSessionGeneration();
    setError('');
    if (getSessionGeneration() !== gen) {
      setError('SESSION_SUPERSEDED');
      setDocs([]);
      return;
    }
    try {
      await createPartnerApplication(API, token ?? '', {
        kind: 'BOUTIQUE',
        boutique_name: name,
        documents: docs,
      });
      setSubmitted(true);
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : 'SUBMIT_FAILED');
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
      <PartnerView data={data} />
    </ScrollView>
  );
}

function PartnerView({ data }: { data: Record<string, unknown> | null }) {
  const partner = (data?.partner ?? {}) as Record<string, unknown>;
  const apps = (partner?.applications as { id: string; state: string }[] | undefined) ?? [];
  const listings = (partner?.listings as { id: string; state: string }[] | undefined) ?? [];
  const payable = partner?.payable_paise as number | undefined;
  return (
    <>
      <Text style={sub}>Applications</Text>
      {apps.map((a) => (
        <Text key={a.id}>{a.state}</Text>
      ))}
      <Text style={sub}>Listings</Text>
      {listings.map((l) => (
        <Text key={l.id}>{l.state}</Text>
      ))}
      <Text style={sub}>Payouts</Text>
      <Text>Payable: {payable != null ? `₹${(payable / 100).toFixed(2)}` : '—'}</Text>
    </>
  );
}
