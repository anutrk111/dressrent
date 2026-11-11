import { useEffect, useState } from 'react';
import { ScrollView, TextInput, View } from 'react-native';
import { cssInterop } from 'nativewind';
import { completePasswordChange, getCatalog, getMe, myOrders, passwordLogin, requestOtp, verifyOtp, type CatalogEntry, type MyOrder } from '@dressrent/api-client';
import { AppButton, AppText, Card, StatusBadge } from '../components/ui/core';
import { completeSignIn, staffSignIn } from '../lib/authFlow';
import { track } from '../lib/analyticsClient';
import { clearToken, getToken, session, subscribe } from '../lib/session';

const Input = cssInterop(TextInput, { className: 'style' });
const StyledView = cssInterop(View, { className: 'style' });
const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const inr = (p: number) => `₹${(p / 100).toLocaleString('en-IN')}`;

export default function Customer() {
  const [mobile, setMobile] = useState('');
  const [challenge, setChallenge] = useState('');
  const [code, setCode] = useState('');
  const [mode, setMode] = useState<'otp' | 'staff'>('otp');
  const [loginId, setLoginId] = useState('');
  const [password, setPassword] = useState('');
  const [change, setChange] = useState<{ token: string; finish: (pw: string) => Promise<unknown> } | null>(null);
  const [newPw, setNewPw] = useState('');
  const [confirmPw, setConfirmPw] = useState('');
  const [me, setMe] = useState<{ mobile: string; permissions: string[] } | null>(null);
  const [catalog, setCatalog] = useState<CatalogEntry[]>([]);
  const [orders, setOrders] = useState<MyOrder[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => { track('app_opened'); return subscribe(() => { if (!getToken()) { setMe(null); setOrders([]); } }); }, []);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true); setError('');
    try { await fn(); } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { setBusy(false); }
  };

  async function load() {
    const [m, c, o] = await Promise.all([getMe(API, getToken() ?? ''), getCatalog(API), myOrders(API, getToken() ?? '')]);
    setMe(m as { mobile: string; permissions: string[] });
    setCatalog(c.items);
    setOrders(o.orders);
  }

  return (
    <ScrollView className="flex-1 bg-background">
      <StyledView className="gap-4 p-5">
        <AppText variant="display">DressRent</AppText>
        <AppText variant="caption">Occasion wear on rent — Raipur</AppText>
        {!me ? (
          <Card>
            <StyledView className="gap-3">
              <AppText variant="title">Sign in</AppText>
              <StyledView className="flex-row gap-2">
                <AppButton variant={mode === 'otp' ? 'primary' : 'secondary'} size="sm" onPress={() => { setMode('otp'); setChange(null); setError(''); }}>Customer (OTP)</AppButton>
                <AppButton variant={mode === 'staff' ? 'primary' : 'secondary'} size="sm" onPress={() => { setMode('staff'); setChallenge(''); setError(''); }}>Staff (ID)</AppButton>
              </StyledView>
              {mode === 'otp' ? (
                <>
                  <AppText variant="caption">OTP verification on your mobile number.</AppText>
                  <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Mobile number" placeholderTextColor="#71717a" keyboardType="phone-pad" value={mobile} onChangeText={setMobile} />
                  {!challenge ? (
                    <AppButton loading={busy} disabled={!mobile} onPress={() => void run(async () => setChallenge((await requestOtp(API, mobile)).challenge_id))}>Send code</AppButton>
                  ) : (
                    <>
                      <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Verification code" placeholderTextColor="#71717a" keyboardType="number-pad" value={code} onChangeText={setCode} />
                      <AppButton loading={busy} disabled={!code} onPress={() => void run(async () => { const t = await verifyOtp(API, challenge, code); await completeSignIn(session, t.access_token, (tk) => getMe(API, tk)); track('login_completed'); await load(); })}>Verify</AppButton>
                    </>
                  )}
                </>
              ) : change ? (
                <>
                  <AppText variant="caption">Set a new password (at least 10 characters).</AppText>
                  <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="New password" placeholderTextColor="#71717a" secureTextEntry value={newPw} onChangeText={setNewPw} />
                  <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Confirm password" placeholderTextColor="#71717a" secureTextEntry value={confirmPw} onChangeText={setConfirmPw} />
                  <AppButton loading={busy} disabled={newPw.length < 10 || newPw !== confirmPw} onPress={() => void run(async () => { await change.finish(newPw); setChange(null); track('login_completed'); await load(); })}>Set password and sign in</AppButton>
                </>
              ) : (
                <>
                  <AppText variant="caption">Staff ID and password.</AppText>
                  <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Login ID" placeholderTextColor="#71717a" autoCapitalize="none" value={loginId} onChangeText={setLoginId} />
                  <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Password" placeholderTextColor="#71717a" secureTextEntry value={password} onChangeText={setPassword} />
                  <AppButton loading={busy} disabled={!loginId.trim() || !password} onPress={() => void run(async () => {
                    const r = await staffSignIn(session, {
                      passwordLogin: () => passwordLogin(API, loginId.trim(), password),
                      completePasswordChange: (ct, pw) => completePasswordChange(API, ct, pw),
                      fetchMe: (tk) => getMe(API, tk),
                    });
                    setPassword('');
                    if (r.kind === 'change_required') {
                      setChange({ token: r.change_token, finish: (pw) => r.finish(pw) });
                    } else {
                      track('login_completed');
                      await load();
                    }
                  })}>Sign in</AppButton>
                </>
              )}
            </StyledView>
          </Card>
        ) : (
          <Card>
            <StyledView className="flex-row items-center justify-between">
              <StyledView>
                <AppText variant="title">{me.mobile}</AppText>
                <AppText variant="caption">{me.permissions.length ? me.permissions.join(', ') : 'customer'}</AppText>
              </StyledView>
              <AppButton variant="secondary" size="sm" onPress={() => void run(async () => { await clearToken(); setMe(null); })}>Sign out</AppButton>
            </StyledView>
          </Card>
        )}
        {error ? <AppText variant="caption" className="text-destructive">Error: {error}</AppText> : null}
        {me ? (
          <>
            <AppText variant="title">Catalog</AppText>
            {catalog.map((i) => (
              <Card key={i.listing_id}>
                <StyledView className="flex-row items-center justify-between">
                  <StyledView>
                    <AppText>{i.category}</AppText>
                    <AppText variant="caption">Deposit {inr(i.deposit_paise)}</AppText>
                  </StyledView>
                  <AppText className="font-semibold">{inr(i.rent_paise)}/day</AppText>
                </StyledView>
              </Card>
            ))}
            <AppText variant="title">My orders</AppText>
            {orders.length === 0 ? <AppText variant="caption">No orders yet.</AppText> : orders.map((o) => (
              <Card key={o.order_id}>
                <StyledView className="flex-row items-center justify-between">
                  <StyledView>
                    <AppText className="font-mono">{o.order_ref}</AppText>
                    <AppText variant="caption">{o.item_count} item(s)</AppText>
                  </StyledView>
                  <StatusBadge state={o.state} />
                </StyledView>
              </Card>
            ))}
          </>
        ) : null}
      </StyledView>
    </ScrollView>
  );
}
