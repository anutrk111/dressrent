import { useCallback, useEffect, useState } from 'react';
import { getToken, subscribe } from '../lib/session';
import { Pressable, ScrollView, Text } from 'react-native';
import { myPartner } from '@dressrent/api-client';

const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';

export default function Owner() {
  const [token, setTok] = useState(getToken());
  useEffect(() => subscribe(() => setTok(getToken())), []);
  const [data, setData] = useState<Record<string, unknown> | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    if (!token) { setError('SIGN_IN_REQUIRED'); return; }
    setBusy(true); setError('');
    try { setData((await myPartner(API, token)).partner); }
    catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    setBusy(false);
  }, [token]);
  useEffect(() => { void load(); }, [load]);

  const apps = (data?.applications ?? []) as { id: string; type: string; state: string }[];
  const listings = (data?.listings ?? []) as { id: string; publication_state: string; category: string; rent_paise: number; deposit_paise: number }[];
  const payable = (data?.payable ?? {}) as { funded_paise?: number; completed_paise?: number };

  return (
    <ScrollView contentContainerStyle={{ padding: 24, gap: 12 }}>
      <Text style={{ fontSize: 22 }}>Owner workspace</Text>
      {!token ? <Text accessibilityRole="alert">Sign in on the home tab.</Text> : null}
      {busy ? <Text>Loading…</Text> : null}
      <Text style={{ fontWeight: 'bold' }}>Applications</Text>
      {apps.length === 0 && data ? <Text>No applications yet.</Text> : null}
      {apps.map((a) => <Text key={a.id}>· {a.type} — {a.state}</Text>)}
      <Text style={{ fontWeight: 'bold' }}>Listings</Text>
      {listings.map((l) => (
        <Text key={l.id}>· {l.category} — {l.publication_state} · rent ₹{(l.rent_paise / 100).toFixed(0)} · deposit ₹{(l.deposit_paise / 100).toFixed(0)}</Text>
      ))}
      <Text style={{ fontWeight: 'bold' }}>Earnings</Text>
      <Text>Funded ₹{((payable.funded_paise ?? 0) / 100).toFixed(0)} · paid out ₹{((payable.completed_paise ?? 0) / 100).toFixed(0)}</Text>
      {token ? <Pressable accessibilityRole="button" onPress={() => void load()}><Text>Refresh</Text></Pressable> : null}
      {error ? <Text accessibilityRole="alert">Error: {error}</Text> : null}
    </ScrollView>
  );
}
