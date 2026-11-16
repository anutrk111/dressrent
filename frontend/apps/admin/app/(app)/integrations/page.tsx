'use client';
import {
  analyticsTestEvent, deleteIntegration, listIntegrations, setIntegrationEnabled, testIntegration, upsertIntegration,
} from '@dressrent/api-client';
import type {
  IntegrationField, IntegrationProvider, IntegrationView, IntegrationsResponse,
} from '@dressrent/api-client';
import {
  AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter,
  AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, Badge, Button, Column, DataTable, DateTimeText, DialogContent,
  DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, FormField, Input, PageHeader,
  SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, SwitchRoot, toast,
} from '@dressrent/ui';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { BFF } from '../../../lib/session';

const CATEGORY_LABELS: Record<string, string> = {
  OTP: 'OTP / SMS',
  PAYMENT: 'Payment gateway',
  PAYOUT: 'Payouts',
  WHATSAPP: 'WhatsApp / notifications',
  STORAGE: 'Object storage',
  TRYON: 'AI try-on',
};
const STATUS_VARIANTS: Record<string, 'success' | 'warning' | 'destructive' | 'info' | 'outline'> = {
  NOT_CONFIGURED: 'outline',
  DRAFT: 'outline',
  CONFIGURED_UNTESTED: 'warning',
  TESTING: 'info',
  TEST_FAILED: 'destructive',
  CONNECTION_VERIFIED: 'info',
  FLOW_VERIFIED: 'success',
  VERIFIED: 'success',
  ACTIVE: 'success',
  DEGRADED: 'warning',
  DISABLED: 'outline',
  ERROR: 'destructive',
};
const MODE_LABELS: Record<string, string> = {
  NONE: 'Not configured',
  MOCK: 'Mock',
  DEVELOPMENT: 'Development',
  SANDBOX: 'Sandbox',
  LIVE_UNVERIFIED: 'Live (unverified)',
  LIVE_VERIFIED: 'Live (verified)',
};
const isSecretKind = (f: IntegrationField) => f.kind === 'IDENTIFIER' || f.kind === 'SECRET';

export default function Integrations() {
  const [data, setData] = useState<IntegrationsResponse | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void listIntegrations(BFF, '')
      .then(setData)
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);

  const [editing, setEditing] = useState<string | null>(null);
  const [provider, setProvider] = useState('');
  const [environment, setEnvironment] = useState('');
  const [settings, setSettings] = useState<Record<string, string>>({});
  const [secretInputs, setSecretInputs] = useState<Record<string, string>>({});
  const [secretRemovals, setSecretRemovals] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testingEvent, setTestingEvent] = useState(false);
  const [formError, setFormError] = useState('');

  const view = useMemo(() => data?.integrations.find((i) => i.category === editing) ?? null, [data, editing]);
  const catalog = useMemo(() => data?.catalog.find((c) => c.category === editing) ?? null, [data, editing]);
  const spec: IntegrationProvider | undefined = useMemo(
    () => catalog?.providers.find((p) => p.key === provider),
    [catalog, provider],
  );

  const openEditor = (category: string) => {
    const v = data?.integrations.find((i) => i.category === category);
    const c = data?.catalog.find((x) => x.category === category);
    const p = v?.provider ?? c?.providers[0]?.key ?? '';
    const s = c?.providers.find((x) => x.key === p);
    const env = v?.environment ?? s?.environments[0] ?? '';
    setProvider(p);
    setEnvironment(env);
    setSettings({ ...(v?.settings ?? {}) });
    setSecretInputs({});
    setSecretRemovals(new Set());
    setFormError('');
    setEditing(category);
  };

  const dirtyProviderOrEnv = !!view && (view.provider !== provider || view.environment !== environment);

  const save = () => {
    if (!editing || !spec) return;
    setFormError('');
    for (const f of spec.fields.filter((x) => !isSecretKind(x) && x.required)) {
      if ((settings[f.key] ?? '') === '') {
        setFormError(`${f.label} is required`);
        return;
      }
    }
    const secrets: Record<string, string | null> = {};
    for (const f of spec.fields.filter(isSecretKind)) {
      const input = secretInputs[f.key] ?? '';
      if (input !== '') secrets[f.key] = input;
      else if (secretRemovals.has(f.key)) secrets[f.key] = null;
      else if (f.required && !view?.secrets.find((s) => s.key === f.key && s.present)) {
        setFormError(`${f.label} is required`);
        return;
      }
    }
    const body = {
      provider,
      environment,
      settings: Object.fromEntries(
        spec.fields.filter((f) => !isSecretKind(f)).map((f) => [f.key, settings[f.key] ?? '']),
      ),
      secrets,
      expected_revision: view?.revision ?? null,
    };
    // Drop empty optional settings so server-side format checks don't fire on blanks.
    for (const f of spec.fields.filter((x) => !isSecretKind(x) && !x.required)) {
      if (body.settings[f.key] === '') delete body.settings[f.key];
    }
    setBusy(true);
    void upsertIntegration(BFF, '', editing, body)
      .then(() => { toast.success('Configuration saved'); setEditing(null); load(); })
      .catch((e) => setFormError(e instanceof Error ? e.message : 'FAILED'))
      .finally(() => setBusy(false));
  };

  const runTest = (category: string) => {
    setTesting(true);
    void testIntegration(BFF, '', category)
      .then((r) => {
        toast[r.test.verified ? 'success' : 'info'](r.test.message || r.test.code);
        load();
      })
      .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))
      .finally(() => setTesting(false));
  };

  const toggleEnabled = (v: IntegrationView, enabled: boolean) => {
    const call = (confirmLive: boolean) =>
      void setIntegrationEnabled(BFF, '', v.category, enabled, confirmLive)
        .then(() => { toast.success(enabled ? 'Enabled' : 'Disabled'); load(); })
        .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'));
    if (enabled && v.environment === 'LIVE') {
      // Server still enforces VERIFIED-at-current-revision; this is the explicit
      // LIVE confirmation the API requires.
      call(true);
    } else {
      call(false);
    }
  };

  const cols: Column<IntegrationView>[] = [
    { key: 'cat', header: 'Provider area', cell: (v) => <span className="font-medium">{CATEGORY_LABELS[v.category] ?? v.category}</span> },
    { key: 'status', header: 'Status', cell: (v) => <Badge variant={STATUS_VARIANTS[v.status] ?? 'outline'}>{v.status.replaceAll('_', ' ')}</Badge> },
    { key: 'mode', header: 'Mode', cell: (v) => <Badge variant={v.mode === 'MOCK' ? 'warning' : v.mode.startsWith('LIVE') ? 'info' : 'outline'}>{MODE_LABELS[v.mode] ?? v.mode}</Badge> },
    { key: 'provider', header: 'Provider', cell: (v) => v.provider ?? '—' },
    { key: 'env', header: 'Environment', cell: (v) => v.environment ?? '—' },
    { key: 'enabled', header: 'Enabled', cell: (v) => v.enabled ? <Badge variant="success">ENABLED</Badge> : <Badge variant="outline">DISABLED</Badge> },
    { key: 'runtime', header: 'Runtime', cell: (v) => (
      <div className="flex flex-col gap-1">
        <span className="font-mono text-xs text-muted-foreground">{v.runtime.adapter}</span>
        {v.runtime.active ? <Badge variant="success">ACTIVE</Badge> : v.runtime.restart_required ? <Badge variant="warning">RESTART REQUIRED</Badge> : null}
      </div>
    ) },
    { key: 'test', header: 'Last test', cell: (v) => v.last_test_at ? <div className="flex flex-col"><DateTimeText iso={v.last_test_at} /><span className="font-mono text-xs text-muted-foreground">{v.last_test_code ?? ''}</span></div> : '—' },
    { key: 'act', header: '', cell: (v) => <Button size="sm" variant="secondary" onClick={() => openEditor(v.category)}>Configure</Button> },
  ];

  const secretFields = spec?.fields.filter(isSecretKind) ?? [];
  const plainFields = spec?.fields.filter((f) => !isSecretKind(f)) ?? [];

  const sendTestEvent = () => {
    setTestingEvent(true);
    void analyticsTestEvent(BFF, '')
      .then((r) => {
        if (r.queued) toast.success('Analytics test event queued (delivery not confirmed)');
        else toast.info('Analytics not configured');
      })
      .catch((e) => toast.error(e instanceof Error ? e.message : 'Test event failed'))
      .finally(() => setTestingEvent(false));
  };

  return (
    <>
      <PageHeader
        title="Integrations & providers"
        description="Provider configuration for OTP/SMS, payments, payouts, WhatsApp, object storage and AI try-on. Secrets are write-only and encrypted at rest; saved values are never returned. Mock and sandbox results are not proof of a live provider."
        actions={
          <Button size="sm" variant="secondary" disabled={testingEvent} onClick={sendTestEvent}>
            {testingEvent ? 'Sending…' : 'Analytics test event'}
          </Button>
        }
      />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable
        columns={cols}
        rows={data?.integrations ?? null}
        loading={data === null && !error}
        rowKey={(v) => v.category}
        empty={{ title: 'No integrations', hint: 'Provider categories could not be loaded.' }}
      />
      <p className="mt-3 text-xs text-muted-foreground">
        Real provider adapters are not implemented yet — the runtime always reports the configured adapter and whether a restart is required before saved credentials take effect.
      </p>

      <DialogRoot open={editing !== null} onOpenChange={(o) => !o && setEditing(null)}>
        <DialogContent className="max-h-[85vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{editing ? CATEGORY_LABELS[editing] ?? editing : ''} configuration</DialogTitle>
            <DialogDescription>
              {view?.status === 'NOT_CONFIGURED' || !view
                ? 'No configuration saved yet.'
                : `${view.status} · mode ${MODE_LABELS[view.mode] ?? view.mode}. ${view.runtime.message}`}
            </DialogDescription>
          </DialogHeader>
          {view && catalog ? (
            <div className="grid gap-4 text-sm">
              {view.runtime.restart_required ? (
                <p className="rounded-md border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning">
                  Saved changes are not active in the running service. New credentials take effect after the documented activation flow (adapter availability + restart).
                </p>
              ) : null}
              <div className="grid grid-cols-2 gap-3">
                <FormField label="Provider">
                  <SelectRoot value={provider} onValueChange={(v) => { setProvider(v); setSecretInputs({}); setSecretRemovals(new Set()); setSettings({}); }}>
                    <SelectTrigger><SelectValue /></SelectTrigger>
                    <SelectContent>
                      {catalog.providers.map((p) => <SelectItem key={p.key} value={p.key}>{p.label}{p.candidate ? ' (candidate)' : ''}</SelectItem>)}
                    </SelectContent>
                  </SelectRoot>
                </FormField>
                <FormField label="Environment">
                  <SelectRoot value={environment} onValueChange={setEnvironment}>
                    <SelectTrigger><SelectValue /></SelectTrigger>
                    <SelectContent>
                      {(spec?.environments ?? []).map((e) => <SelectItem key={e} value={e}>{e}</SelectItem>)}
                    </SelectContent>
                  </SelectRoot>
                </FormField>
              </div>
              {spec?.note ? <p className="text-xs text-muted-foreground">{spec.note}</p> : null}
              {spec && !spec.testable ? (
                <p className="rounded-md border border-border px-3 py-2 text-xs text-muted-foreground">
                  This provider has no safe verification probe — “Test connection” will report that verification is unavailable rather than claiming success.
                </p>
              ) : null}
              {dirtyProviderOrEnv && view && (view.provider || view.environment) ? (
                <p className="rounded-md border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning">
                  Changing provider or environment clears all stored secrets — they must be re-entered.
                </p>
              ) : null}
              {plainFields.map((f) => (
                <FormField key={f.key} label={f.label} hint={f.hint ?? undefined}>
                  {f.kind === 'BOOL' ? (
                    <SelectRoot value={settings[f.key] ?? 'false'} onValueChange={(v) => setSettings({ ...settings, [f.key]: v })}>
                      <SelectTrigger><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="true">true</SelectItem>
                        <SelectItem value="false">false</SelectItem>
                      </SelectContent>
                    </SelectRoot>
                  ) : (
                    <Input
                      value={settings[f.key] ?? ''}
                      onChange={(e) => setSettings({ ...settings, [f.key]: e.target.value })}
                      placeholder={f.required ? '' : 'optional'}
                      inputMode={f.kind === 'URL' ? 'url' : undefined}
                    />
                  )}
                </FormField>
              ))}
              {secretFields.length > 0 ? (
                <div className="grid gap-3 rounded-md border border-border p-3">
                  <p className="text-xs font-medium text-muted-foreground">
                    Credentials — stored encrypted, never displayed. Leave blank to keep the saved value.
                  </p>
                  {secretFields.map((f) => {
                    const saved = view?.secrets.find((s) => s.key === f.key);
                    const removed = secretRemovals.has(f.key);
                    return (
                      <FormField key={f.key} label={`${f.label}${f.required ? ' *' : ''}`} hint={f.hint ?? undefined}>
                        <div className="flex items-center gap-2">
                          <Input
                            type="password"
                            autoComplete="off"
                            value={secretInputs[f.key] ?? ''}
                            onChange={(e) => {
                              setSecretInputs({ ...secretInputs, [f.key]: e.target.value });
                              if (e.target.value !== '') {
                                setSecretRemovals((s) => { const n = new Set(s); n.delete(f.key); return n; });
                              }
                            }}
                            placeholder={saved?.present ? `saved: ${saved.masked ?? '••••••••'}` : f.required ? 'required' : 'not set'}
                            aria-label={f.label}
                          />
                          {saved?.present ? (
                            <Button
                              size="sm"
                              variant="secondary"
                              onClick={() => {
                                setSecretRemovals((s) => new Set(s).add(f.key));
                                setSecretInputs({ ...secretInputs, [f.key]: '' });
                              }}
                            >
                              {removed ? 'Undo remove' : 'Remove'}
                            </Button>
                          ) : null}
                        </div>
                        {removed ? <p className="text-xs text-destructive">Will be removed on save.</p> : null}
                      </FormField>
                    );
                  })}
                </div>
              ) : null}
              {formError ? <p role="alert" className="text-sm text-destructive">{formError}</p> : null}
              <DialogFooter className="sm:justify-between">
                <div className="flex items-center gap-3">
                  {view && view.status !== 'NOT_CONFIGURED' ? (
                    <>
                      <Button size="sm" variant="secondary" disabled={testing} onClick={() => runTest(view.category)}>
                        {testing ? 'Testing…' : 'Test connection'}
                      </Button>
                      <AlertDialogRoot>
                        <AlertDialogTrigger asChild><Button size="sm" variant="destructive">Remove</Button></AlertDialogTrigger>
                        <AlertDialogContent>
                          <AlertDialogTitle>Remove {CATEGORY_LABELS[view.category] ?? view.category} configuration?</AlertDialogTitle>
                          <AlertDialogDescription>
                            Deletes the saved provider configuration and encrypted secrets for this category. The running adapter is unchanged.
                          </AlertDialogDescription>
                          <AlertDialogFooter>
                            <AlertDialogCancel />
                            <AlertDialogAction destructive onClick={() => void deleteIntegration(BFF, '', view.category).then(() => { toast.success('Removed'); setEditing(null); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Remove</AlertDialogAction>
                          </AlertDialogFooter>
                        </AlertDialogContent>
                      </AlertDialogRoot>
                    </>
                  ) : null}
                </div>
                <div className="flex items-center gap-3">
                  {view && view.status !== 'NOT_CONFIGURED' ? (
                    <span className="flex items-center gap-2 text-xs text-muted-foreground">
                      Enabled
                      <SwitchRoot
                        checked={view.enabled}
                        disabled={busy}
                        onCheckedChange={(checked) => toggleEnabled(view, checked)}
                        aria-label="Enable integration"
                      />
                    </span>
                  ) : null}
                  <Button variant="secondary" onClick={() => setEditing(null)}>Cancel</Button>
                  <Button disabled={busy || !spec} onClick={save}>{busy ? 'Saving…' : 'Save'}</Button>
                </div>
              </DialogFooter>
            </div>
          ) : null}
        </DialogContent>
      </DialogRoot>
    </>
  );
}
