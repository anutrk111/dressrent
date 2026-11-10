'use client';
import { createUser, listCities, listRoles } from '@dressrent/api-client';
import type { AdminCity, Role, UserGrant } from '@dressrent/api-client';
import {
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogRoot,
  AlertDialogTitle,
  AlertDialogFooter,
  Badge,
  Button,
  FormField,
  Input,
  SelectContent,
  SelectItem,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
  SheetContent,
  SheetDescription,
  SheetRoot,
  SheetTitle,
  toast,
} from '@dressrent/ui';
import { Copy, Plus, RefreshCw, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { BFF } from '../../lib/session';

const GLOBAL = '__global__';
const ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789';

function generatePassword(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (b) => ALPHABET[b % ALPHABET.length]).join('');
}

const MESSAGES: Record<string, string> = {
  INVALID_MOBILE: 'Mobile must be in +91… (E.164) format.',
  INVALID_LOGIN_ID: 'Login ID must be 3–64 chars: lowercase letters, digits, dot, dash, underscore.',
  WEAK_PASSWORD: 'Temporary password must be ≥10 characters and not equal to the login ID.',
  UNKNOWN_ROLE: 'Pick a valid role.',
  UNKNOWN_CITY: 'Pick a valid city.',
  USER_ALREADY_STAFF: 'That mobile already belongs to a staff account.',
  LOGIN_ID_TAKEN: 'That login ID is already taken.',
  ROLE_ESCALATION: 'You cannot grant permissions you do not hold in that scope.',
  FORBIDDEN: 'You do not have user-management access.',
  VALIDATION_FAILED: 'Check the form — at least one role grant is required.',
  IDEMPOTENCY_KEY_REUSED: 'Submission conflict — try again.',
};

function code(e: unknown): string {
  return e instanceof Error ? e.message : 'FAILED';
}
function fields(e: unknown): { existing_display_name?: string } {
  return (e as { fields?: { existing_display_name?: string } })?.fields ?? {};
}

interface GrantRow {
  role_key: string;
  city_id: string;
}

export function CreateUserSheet({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  onCreated: () => void;
}) {
  const [name, setName] = useState('');
  const [mobile, setMobile] = useState('+91');
  const [loginId, setLoginId] = useState('');
  const [tempPw, setTempPw] = useState(generatePassword);
  const [showPw, setShowPw] = useState(false);
  const [grants, setGrants] = useState<GrantRow[]>([{ role_key: '', city_id: GLOBAL }]);
  const [roles, setRoles] = useState<Role[]>([]);
  const [cities, setCities] = useState<AdminCity[]>([]);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<{ open: boolean; name?: string }>({ open: false });
  // One idempotency key per form intent: retries of the SAME submission
  // replay safely; a changed intent (confirm-existing) mints a new key.
  const [idemKey, setIdemKey] = useState(() => crypto.randomUUID());
  const [issued, setIssued] = useState<{ login_id: string; temp_password: string } | null>(null);

  useEffect(() => {
    if (!open) return;
    void Promise.all([listRoles(BFF, ''), listCities(BFF, '').catch(() => ({ cities: [] as AdminCity[] }))])
      .then(([r, c]) => {
        setRoles(r.roles);
        setCities(c.cities);
      })
      .catch((e) => setError(code(e)));
  }, [open]);

  function reset() {
    setName('');
    setMobile('+91');
    setLoginId('');
    setTempPw(generatePassword());
    setShowPw(false);
    setGrants([{ role_key: '', city_id: GLOBAL }]);
    setError('');
    setIssued(null);
    setConfirm({ open: false });
    setIdemKey(crypto.randomUUID());
  }

  function setGrant(i: number, patch: Partial<GrantRow>) {
    setGrants((g) => g.map((row, j) => (j === i ? { ...row, ...patch } : row)));
  }

  const valid =
    name.trim().length > 0 &&
    /^\\+\\d{8,15}$/.test(mobile.trim()) &&
    loginId.trim().length >= 3 &&
    tempPw.length >= 10 &&
    grants.length > 0 &&
    grants.every((g) => g.role_key.length > 0);

  async function submit(confirmExisting: boolean) {
    if (busy) return;
    setError('');
    setBusy(true);
    try {
      const body = {
        mobile: mobile.trim(),
        display_name: name.trim(),
        login_id: loginId.trim().toLowerCase(),
        temp_password: tempPw,
        grants: grants.map<UserGrant>((g) => ({
          role_key: g.role_key,
          ...(g.city_id === GLOBAL ? {} : { city_id: g.city_id }),
        })),
        ...(confirmExisting ? { confirm_existing: true } : {}),
      };
      // A changed intent (confirm-existing) is a new operation → fresh key.
      const key = confirmExisting ? crypto.randomUUID() : idemKey;
      const r = await createUser(BFF, '', body, key);
      setIssued({ login_id: body.login_id, temp_password: tempPw });
      toast.success(r.promoted ? 'Customer account promoted to staff' : 'Staff user created');
      onCreated();
    } catch (e) {
      if (code(e) === 'MOBILE_EXISTS_CONFIRM_REQUIRED' && !confirmExisting) {
        setConfirm({ open: true, name: fields(e).existing_display_name ?? undefined });
      } else {
        setError(MESSAGES[code(e)] ?? `Failed (${code(e)})`);
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <SheetRoot open={open} onOpenChange={onOpenChange}>
      <SheetContent className="overflow-y-auto sm:max-w-md">
        <SheetTitle>New staff user</SheetTitle>
        <SheetDescription>
          The user signs in with the ID and temporary password below, then must set a new password on first login.
        </SheetDescription>
        {issued ? (
          <div className="mt-6 grid gap-3 rounded-lg border border-border bg-muted/40 p-4">
            <p className="text-sm font-medium">Credentials — shown once</p>
            <div className="grid gap-1 text-sm">
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Login ID</span>
                <span className="flex items-center gap-2 font-mono">{issued.login_id}
                  <Button size="icon" variant="ghost" aria-label="Copy login ID"
                    onClick={() => void navigator.clipboard.writeText(issued.login_id).then(() => toast.success('Copied'))}>
                    <Copy className="size-3.5" />
                  </Button>
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Temp password</span>
                <span className="flex items-center gap-2 font-mono">{issued.temp_password}
                  <Button size="icon" variant="ghost" aria-label="Copy password"
                    onClick={() => void navigator.clipboard.writeText(issued.temp_password).then(() => toast.success('Copied'))}>
                    <Copy className="size-3.5" />
                  </Button>
                </span>
              </div>
            </div>
            <p className="text-xs text-muted-foreground">This password is not stored anywhere readable. The user must change it at first sign-in.</p>
            <Button onClick={() => { reset(); onOpenChange(false); }}>Done</Button>
          </div>
        ) : (
          <form
            className="mt-6 grid gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              void submit(false);
            }}
          >
            <FormField label="Name">
              <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="Full name" required />
            </FormField>
            <FormField label="Mobile" hint="E.164 format — must match the number the user would type at OTP login.">
              <Input value={mobile} onChange={(e) => setMobile(e.target.value)} placeholder="+91…" required />
            </FormField>
            <FormField label="Login ID" hint="Lowercase; the user types it at sign-in.">
              <Input value={loginId} onChange={(e) => setLoginId(e.target.value)} placeholder="ops.person" autoCapitalize="none" spellCheck={false} required />
            </FormField>
            <FormField label="Temporary password" hint="≥10 characters; forced change on first login.">
              <div className="flex gap-2">
                <Input type={showPw ? 'text' : 'password'} value={tempPw} onChange={(e) => setTempPw(e.target.value)} className="font-mono" required />
                <Button type="button" variant="secondary" onClick={() => setShowPw((s) => !s)}>{showPw ? 'Hide' : 'Show'}</Button>
                <Button type="button" variant="secondary" aria-label="Generate password" onClick={() => setTempPw(generatePassword())}>
                  <RefreshCw className="size-4" />
                </Button>
              </div>
            </FormField>
            <div className="grid gap-2">
              <div className="flex items-center justify-between">
                <p className="text-sm font-medium">Role grants <span className="text-muted-foreground">(≥1)</span></p>
                <Button type="button" size="sm" variant="secondary" onClick={() => setGrants((g) => [...g, { role_key: '', city_id: GLOBAL }])}>
                  <Plus className="size-4" /> Add
                </Button>
              </div>
              {grants.map((g, i) => (
                <div key={i} className="flex items-center gap-2">
                  <SelectRoot value={g.role_key} onValueChange={(v) => setGrant(i, { role_key: v })}>
                    <SelectTrigger className="flex-1"><SelectValue placeholder="Role" /></SelectTrigger>
                    <SelectContent><SelectViewport>
                      {roles.map((r) => <SelectItem key={r.key} value={r.key}>{r.key}</SelectItem>)}
                    </SelectViewport></SelectContent>
                  </SelectRoot>
                  <SelectRoot value={g.city_id} onValueChange={(v) => setGrant(i, { city_id: v })}>
                    <SelectTrigger className="flex-1"><SelectValue placeholder="Scope" /></SelectTrigger>
                    <SelectContent><SelectViewport>
                      <SelectItem value={GLOBAL}>All cities</SelectItem>
                      {cities.map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}
                    </SelectViewport></SelectContent>
                  </SelectRoot>
                  <Button type="button" size="icon" variant="ghost" aria-label="Remove grant" disabled={grants.length === 1}
                    onClick={() => setGrants((gs) => gs.filter((_, j) => j !== i))}>
                    <Trash2 className="size-4" />
                  </Button>
                </div>
              ))}
            </div>
            {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
            <Button type="submit" loading={busy} disabled={!valid}>Create user</Button>
          </form>
        )}
        <AlertDialogRoot open={confirm.open} onOpenChange={(v) => setConfirm((c) => ({ ...c, open: v }))}>
          <AlertDialogContent>
            <AlertDialogTitle>Convert existing customer account?</AlertDialogTitle>
            <AlertDialogDescription>
              This number already has a customer account{confirm.name ? ` (${confirm.name})` : ''}. Converting attaches staff access — order history is preserved.
            </AlertDialogDescription>
            <AlertDialogFooter>
              <AlertDialogCancel />
              <AlertDialogAction onClick={() => { setConfirm({ open: false }); void submit(true); }}>Convert to staff</AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialogRoot>
      </SheetContent>
    </SheetRoot>
  );
}

export function ScopeBadge({ city }: { city: string | null }) {
  return city ? <Badge variant="info">{city}</Badge> : <Badge variant="outline">GLOBAL</Badge>;
}
