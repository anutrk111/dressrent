import { useCallback, useEffect, useState } from 'react';
import { getToken, subscribe } from '../lib/session';
import { RefreshControl, ScrollView, TextInput, View } from 'react-native';
import { cssInterop } from 'nativewind';
import { completeTask, completeTaskWithOtp, myTasks, requestTransferOtp } from '@dressrent/api-client';
import type { MyTask } from '@dressrent/api-client';
import { AppButton, AppText, Card, StatusBadge } from '../components/ui/core';

const Input = cssInterop(TextInput, { className: 'style' });
const StyledView = cssInterop(View, { className: 'style' });
const API = process.env.EXPO_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const short = (v?: string | null) => (v ? `${v.slice(0, 8)}…` : null);

export default function Staff() {
  const [token, setTok] = useState(getToken());
  useEffect(() => subscribe(() => setTok(getToken())), []);
  const [tasks, setTasks] = useState<MyTask[] | null>(null);
  const [custody, setCustody] = useState<Record<string, string>>({});
  const [challenge, setChallenge] = useState<Record<string, string>>({});
  const [otpCode, setOtpCode] = useState<Record<string, string>>({});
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

  const party = (t: string) => t === 'CUSTOMER' || t === 'OWNER';
  async function complete(id: string) {
    const to = custody[id] || 'CUSTOMER';
    try {
      if (party(to)) {
        let ch = challenge[id];
        if (!ch) {
          ch = (await requestTransferOtp(API, token ?? '', id, to)).challenge_id;
          setChallenge({ ...challenge, [id]: ch });
          setError('');
          return;
        }
        await completeTaskWithOtp(API, token ?? '', id, to, ch, otpCode[id] ?? '');
      } else {
        await completeTask(API, token ?? '', id, to);
      }
      await load();
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
  }

  return (
    <ScrollView className="flex-1 bg-background" refreshControl={<RefreshControl refreshing={busy} onRefresh={() => void load()} />}>
      <StyledView className="gap-4 p-5">
        <AppText variant="display">Staff Mode</AppText>
        <AppText variant="caption">Assigned work — handovers are server-confirmed.</AppText>
        {!token ? <AppText variant="caption" className="text-destructive">Sign in on the home tab to see your tasks.</AppText> : null}
        {tasks && tasks.length === 0 ? <AppText variant="caption">No assigned tasks.</AppText> : null}
        {tasks?.map((t) => (
          <Card key={t.task_id}>
            <StyledView className="gap-3">
              <StyledView className="flex-row items-center justify-between">
                <AppText variant="title">{t.kind}</AppText>
                <StatusBadge state={t.state} />
              </StyledView>
              {t.order_item_id ? <AppText variant="caption" className="font-mono">Item {short(t.order_item_id)}</AppText> : null}
              {t.unit_id ? <AppText variant="caption" className="font-mono">Unit {short(t.unit_id)}</AppText> : null}
              {t.visit_id ? <AppText variant="caption" className="font-mono">Visit {short(t.visit_id)}</AppText> : null}
              {t.notes ? <AppText variant="caption">Notes: {t.notes}</AppText> : null}
              {t.state !== 'COMPLETED' ? (
                <StyledView className="gap-2">
                  <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Handover to (CUSTOMER, OWNER, CLEANER…)" placeholderTextColor="#71717a" value={custody[t.task_id] ?? ''} onChangeText={(v) => setCustody({ ...custody, [t.task_id]: v })} />
                  {party(custody[t.task_id] || 'CUSTOMER') && challenge[t.task_id] ? (
                    <Input className="rounded-md border border-input px-3 py-2 text-foreground" placeholder="Handover code from recipient" placeholderTextColor="#71717a" value={otpCode[t.task_id] ?? ''} onChangeText={(v) => setOtpCode({ ...otpCode, [t.task_id]: v })} keyboardType="number-pad" />
                  ) : null}
                  <AppButton size="sm" onPress={() => void complete(t.task_id)}>
                    {party(custody[t.task_id] || 'CUSTOMER') ? (challenge[t.task_id] ? 'Verify code & complete' : 'Request handover code') : 'Confirm handover'}
                  </AppButton>
                </StyledView>
              ) : null}
            </StyledView>
          </Card>
        ))}
        {error ? <AppText variant="caption" className="text-destructive">Error: {error}</AppText> : null}
      </StyledView>
    </ScrollView>
  );
}
