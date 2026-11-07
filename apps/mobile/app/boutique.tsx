import { useCallback, useEffect, useState } from 'react';
import { getToken, subscribe } from '../lib/session';
import { Pressable, ScrollView, Text } from 'react-native';
import { myPartner } from '@dressrent/api-client';

const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';

export default function Boutique() {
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

  const listings = (data?.listings ?? []) as { id: string; publication_state: string; category: string }[];
  const payable = (data?.payable ?? {}) as { funded_paise?: number; reserved_paise?: number; completed_paise?: number };

  return (
    <ScrollView contentContainerStyle={{ padding: 24, gap: 12 }}>
      <Text style={{ fontSize: 22 }}>Boutique partner</Text>
      {!token ? <Text accessibilityRole="alert">Sign in on the home tab.</Text> : null}
      {busy ? <Text>Loading…</Text> : null}
      <Text style={{ fontWeight: 'bold' }}>Garment inventory</Text>
      {listings.map((l) => <Text key={l.id}>· {l.category} — {l.publication_state}</Text>)}
      <Text style={{ fontWeight: 'bold' }}>Payout tracking</Text>
      <Text>Funded ₹{((payable.funded_paise ?? 0) / 100).toFixed(0)} · in-flight ₹{((payable.reserved_paise ?? 0) / 100).toFixed(0)} · paid ₹{((payable.completed_paise ?? 0) / 100).toFixed(0)}</Text>
      {token ? <Pressable accessibilityRole="button" onPress={() => void load()}><Text>Refresh</Text></Pressable> : null}
      {error ? <Text accessibilityRole="alert">Error: {error}</Text> : null}
    </ScrollView>
  );
}
