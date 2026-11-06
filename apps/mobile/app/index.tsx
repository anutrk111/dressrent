import { useState } from 'react';
import { Pressable, Text, View } from 'react-native';
import { getHealth } from '@dressrent/api-client';
export default function Home() {
  const [status, setStatus] = useState('Not checked');
  async function check() {
    try { setStatus((await getHealth(process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787')).status); }
    catch { setStatus('Temporarily unavailable'); }
  }
  return <View style={{padding:24,gap:16}}>
    <Text style={{fontSize:24}}>Helios Micro Systems</Text>
    <Text>Customer, owner, boutique and staff workspaces are being prepared.</Text>
    <Text>Service status: {status}</Text>
    <Pressable accessibilityRole="button" onPress={() => void check()}><Text>Check connection</Text></Pressable>
  </View>;
}
