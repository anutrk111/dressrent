// Individual Owner workspace: registration + document upload + submission.
import { useCallback, useEffect, useState } from 'react';
import { Pressable, ScrollView, Text, TextInput } from 'react-native';
import { getToken } from '../lib/session';
import { pickImage, startUpload, type Picked, type UploadHandle } from '../lib/nativeUpload';
import { createPartnerApplication, myPartner } from '@dressrent/api-client';
const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const box = { padding: 16 } as const;
const sub = { fontWeight: '600' as const, marginTop: 8 };
const button = { borderWidth: 1, padding: 8, marginTop: 8 } as const;
const errText = { color: '#a00' } as const;
const input = { borderWidth: 1, padding: 8 } as const;

type Stage = 'idle' | 'picking' | 'uploading' | 'submitting' | 'submitted';

export default function Owner() {
  const [token] = useState(getToken());
  const [data, setData] = useState<Record<string, unknown> | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [stage, setStage] = useState<Stage>('idle');
  const [progress, setProgress] = useState(0);
  const [docs, setDocs] = useState<string[]>([]);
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
  }, [load]);

  async function addDocument() {
    setError('');
    setStage('picking');
    try {
      const p = await pickImage();
      if (!p) {
        setStage('idle');
        return;
      }
      setPending(p);
      setStage('uploading');
      const h = startUpload(API, token ?? '', 'IDENTITY_DOCUMENT', p, (s, t) =>
        setProgress(t > 0 ? s / t : 0),
      );
      setTask(h);
      const id = await h.promise;
      setDocs((d) => [...d, id]);
      setStage('idle');
      setPending(null);
      setProgress(0);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'UPLOAD_FAILED');
      setStage('idle');
    } finally {
      setTask(null);
    }
  }

  async function submit() {
    if (docs.length === 0 || stage === 'submitting' || stage === 'submitted') return;
    setStage('submitting');
    setError('');
    try {
      await createPartnerApplication(API, token ?? '', { kind: 'INDIVIDUAL', documents: docs });
      setStage('submitted');
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : 'SUBMIT_FAILED');
      setStage('idle');
    }
  }

  const apps = (data?.applications as { id: string; state: string }[] | undefined) ?? [];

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
      <Text style={sub}>Applications</Text>
      {apps.map((a) => (
        <Text key={a.id}>{a.state}</Text>
      ))}
      <Pressable accessibilityRole="button" onPress={() => void load()}>
        <Text>{busy ? 'Loading…' : 'Refresh'}</Text>
      </Pressable>
      {data ? (
        <TextInput style={input} editable={false} value={JSON.stringify(data).slice(0, 400)} multiline />
      ) : null}
    </ScrollView>
  );
}
