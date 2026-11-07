import { useCallback, useEffect, useState } from 'react';
import { getToken, subscribe } from '../lib/session';
import { Pressable, ScrollView, Text, TextInput, View } from 'react-native';
import { completeTask, myTasks } from '@dressrent/api-client';
import type { MyTask } from '@dressrent/api-client';

const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const input = { borderWidth: 1, padding: 8, minWidth: 180 } as const;

export default function Staff() {
  const [token, setTok] = useState(getToken());
  useEffect(() => subscribe(() => setTok(getToken())), []);
  const [tasks, setTasks] = useState<MyTask[] | null>(null);
  const [custody, setCustody] = useState<Record<string, string>>({});
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    if (!token) { setError('SIGN_IN_REQUIRED'); return; }
    setBusy(true); setError('');
    try { setTasks((await myTasks(API, token)).tasks); }
    catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    setBusy(false);
  }, [token]);
  useEffect(() => { void load(); }, [load]);

  async function complete(id: string) {
    try {
      await completeTask(API, token ?? '', id, custody[id] || 'CUSTOMER');
      await load();
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
  }

  return (
    <ScrollView contentContainerStyle={{ padding: 24, gap: 12 }}>
      <Text style={{ fontSize: 22 }}>Staff Mode — assigned work</Text>
      {!token ? <Text accessibilityRole="alert">Sign in on the home tab to see your tasks.</Text> : null}
      {busy ? <Text>Loading…</Text> : null}
      {tasks && tasks.length === 0 ? <Text>No assigned tasks.</Text> : null}
      {tasks?.map((t) => (
        <View key={t.task_id} style={{ borderWidth: 1, padding: 12, gap: 6 }}>
          <Text style={{ fontWeight: 'bold' }}>{t.kind} · {t.state}</Text>
          {t.order_item_id ? <Text>Item {t.order_item_id}</Text> : null}
          {t.unit_id ? <Text>Unit {t.unit_id}</Text> : null}
          {t.visit_id ? <Text>Visit {t.visit_id}</Text> : null}
          {t.notes ? <Text>Notes: {t.notes}</Text> : null}
          {t.state !== 'COMPLETED' ? (
            <>
              <TextInput
                style={input}
                placeholder="Handover to custody (e.g. CUSTOMER, CLEANER)"
                value={custody[t.task_id] ?? ''}
                onChangeText={(v) => setCustody({ ...custody, [t.task_id]: v })}
              />
              <Pressable accessibilityRole="button" onPress={() => void complete(t.task_id)}>
                <Text>Confirm handover / complete</Text>
              </Pressable>
            </>
          ) : null}
        </View>
      ))}
      {token ? (
        <Pressable accessibilityRole="button" onPress={() => void load()}>
          <Text>Refresh</Text>
        </Pressable>
      ) : null}
      {error ? <Text accessibilityRole="alert">Error: {error}</Text> : null}
    </ScrollView>
  );
}
