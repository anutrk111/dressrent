import { useState } from 'react';
import { Pressable, Text, TextInput, View } from 'react-native';
import { getMe, requestOtp, verifyOtp } from '@dressrent/api-client';
import { setToken } from '../lib/session';

const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const input = { borderWidth: 1, padding: 8, minWidth: 220 } as const;

export default function Home() {
  const [mobile, setMobile] = useState('');
  const [challenge, setChallenge] = useState('');
  const [code, setCode] = useState('');
  const [me, setMe] = useState<{ mobile: string; permissions: string[] } | null>(null);
  const [error, setError] = useState('');

  async function run(fn: () => Promise<void>) {
    setError('');
    try { await fn(); } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
  }

  return (
    <View style={{ padding: 24, gap: 16 }}>
      <Text style={{ fontSize: 24 }}>Helios Micro Systems</Text>
      {me ? (
        <>
          <Text>Signed in as {me.mobile}</Text>
          <Text>Capabilities: {me.permissions.length ? me.permissions.join(', ') : 'customer'}</Text>
          <Text>Use the tabs below for your enabled roles.</Text>
        </>
      ) : (
        <>
          <TextInput style={input} placeholder="Mobile number" value={mobile} onChangeText={setMobile} keyboardType="phone-pad" />
          <Pressable accessibilityRole="button" onPress={() => void run(async () => setChallenge((await requestOtp(API, mobile)).challenge_id))}>
            <Text>Send code</Text>
          </Pressable>
          {challenge ? (
            <>
              <TextInput style={input} placeholder="Code" value={code} onChangeText={setCode} keyboardType="number-pad" />
              <Pressable accessibilityRole="button" onPress={() => void run(async () => {
                const tokens = await verifyOtp(API, challenge, code);
                await setToken(tokens.access_token);
                setMe(await getMe(API, tokens.access_token));
              })}>
                <Text>Verify</Text>
              </Pressable>
            </>
          ) : null}
        </>
      )}
      {error ? <Text accessibilityRole="alert">Error: {error}</Text> : null}
    </View>
  );
}
