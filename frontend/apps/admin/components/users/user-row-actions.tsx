'use client';
import {
  grantRole,
  reactivateUser,
  resetUserPassword,
  revokeRoleBinding,
  suspendUser,
  updateUser,
} from '@dressrent/api-client';
import type { AdminCity, AdminUser, AdminUserBinding, Role, UserGrant } from '@dressrent/api-client';
import {
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogRoot,
  AlertDialogTitle,
  Badge,
  Button,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogRoot,
  DialogTitle,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRoot,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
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
import { Copy, MoreHorizontal, RefreshCw } from 'lucide-react';
import { useState } from 'react';
import { BFF } from '../../lib/session';

const GLOBAL = '__global__';
const ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789';
function generatePassword(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (b) => ALPHABET[b % ALPHABET.length]).join('');
}
function code(e: unknown): string {
  return e instanceof Error ? e.message : 'FAILED';
}
const MESSAGES: Record<string, string> = {
  LOGIN_ID_TAKEN: 'That login ID is already taken.',
  INVALID_LOGIN_ID: 'Login ID must be 3–64 chars: lowercase letters, digits, dot, dash, underscore.',
  WEAK_PASSWORD: 'Password must be ≥10 characters and not equal to the login ID.',
  SELF_ACTION: 'You cannot do that to your own account.',
  LAST_USER_MANAGER: 'This is the last user manager — grant another admin first.',
  ROLE_ESCALATION: 'You cannot grant or revoke permissions you do not hold in that scope.',
  NOT_FOUND: 'User or grant no longer exists.',
  FORBIDDEN: 'You do not have access to that account.',
};

export function UserRowActions({
  user,
  meId,
  roles,
  cities,
  onChanged,
}: {
  user: AdminUser;
  meId: string | null;
  roles: Role[];
  cities: AdminCity[];
  onChanged: () => void;
}) {
  const [edit, setEdit] = useState(false);
  const [reset, setReset] = useState(false);
  const [manage, setManage] = useState(false);
  const [suspend, setSuspend] = useState<null | 'SUSPEND' | 'REACTIVATE'>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const isSelf = meId === user.id;
  const suspended = user.status === 'SUSPENDED';

  const [name, setName] = useState(user.display_name ?? '');
  const [loginId, setLoginId] = useState(user.login_id ?? '');
  const [tempPw, setTempPw] = useState(generatePassword);
  const [issuedPw, setIssuedPw] = useState<string | null>(null);

  async function run(fn: () => Promise<unknown>, done: string) {
    if (busy) return;
    setError('');
    setBusy(true);
    try {
      await fn();
      toast.success(done);
      onChanged();
      setEdit(false);
      setSuspend(null);
    } catch (e) {
      setError(MESSAGES[code(e)] ?? `Failed (${code(e)})`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <DropdownMenuRoot>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon" aria-label={`Actions for ${user.display_name ?? user.mobile}`}>
            <MoreHorizontal className="size-4" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onSelect={() => { setName(user.display_name ?? ''); setLoginId(user.login_id ?? ''); setError(''); setEdit(true); }}>
            Edit
          </DropdownMenuItem>
          <DropdownMenuItem disabled={isSelf} onSelect={() => { setTempPw(generatePassword()); setIssuedPw(null); setError(''); setReset(true); }}>
            Reset password
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={() => { setError(''); setManage(true); }}>Manage roles</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            disabled={!suspended && isSelf}
            className={suspended ? '' : 'text-destructive'}
            onSelect={() => { setError(''); setSuspend(suspended ? 'REACTIVATE' : 'SUSPEND'); }}
          >
            {suspended ? 'Reactivate' : 'Suspend'}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenuRoot>

      <DialogRoot open={edit} onOpenChange={setEdit}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Edit user</DialogTitle>
            <DialogDescription>{user.mobile}</DialogDescription>
          </DialogHeader>
          <FormField label="Name">
            <Input value={name} onChange={(e) => setName(e.target.value)} />
          </FormField>
          <FormField label="Login ID" hint="Lowercase letters, digits, dot, dash, underscore.">
            <Input value={loginId} onChange={(e) => setLoginId(e.target.value)} autoCapitalize="none" spellCheck={false} />
          </FormField>
          {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setEdit(false)}>Cancel</Button>
            <Button loading={busy} onClick={() =>
              void run(
                () => updateUser(BFF, '', user.id, {
                  ...(name.trim() !== (user.display_name ?? '') ? { display_name: name.trim() } : {}),
                  ...(loginId.trim().toLowerCase() !== (user.login_id ?? '') ? { login_id: loginId.trim().toLowerCase() } : {}),
                }),
                'User updated',
              )}>
              Save
            </Button>
          </div>
        </DialogContent>
      </DialogRoot>

      <DialogRoot open={reset} onOpenChange={setReset}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Reset password</DialogTitle>
            <DialogDescription>
              Sets a temporary password; the user must change it at next sign-in. Existing sessions are revoked.
            </DialogDescription>
          </DialogHeader>
          {issuedPw ? (
            <div className="grid gap-2 rounded-lg border border-border bg-muted/40 p-4">
              <p className="text-sm font-medium">Temporary password — shown once</p>
              <div className="flex items-center justify-between font-mono text-sm">
                {issuedPw}
                <Button size="icon" variant="ghost" aria-label="Copy password"
                  onClick={() => void navigator.clipboard.writeText(issuedPw).then(() => toast.success('Copied'))}>
                  <Copy className="size-3.5" />
                </Button>
              </div>
              <Button variant="secondary" onClick={() => setReset(false)}>Done</Button>
            </div>
          ) : (
            <>
              <FormField label="Temporary password" hint="≥10 characters.">
                <div className="flex gap-2">
                  <Input value={tempPw} onChange={(e) => setTempPw(e.target.value)} className="font-mono" />
                  <Button type="button" variant="secondary" aria-label="Generate password" onClick={() => setTempPw(generatePassword())}>
                    <RefreshCw className="size-4" />
                  </Button>
                </div>
              </FormField>
              {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
              <div className="flex justify-end gap-2">
                <Button variant="secondary" onClick={() => setReset(false)}>Cancel</Button>
                <Button loading={busy} disabled={tempPw.length < 10} onClick={() =>
                  void (async () => {
                    if (busy) return;
                    setError('');
                    setBusy(true);
                    try {
                      await resetUserPassword(BFF, '', user.id, tempPw, crypto.randomUUID());
                      setIssuedPw(tempPw);
                      toast.success('Password reset — user must change it at next sign-in');
                      onChanged();
                    } catch (e) {
                      setError(MESSAGES[code(e)] ?? `Failed (${code(e)})`);
                    } finally {
                      setBusy(false);
                    }
                  })()}>
                  Reset
                </Button>
              </div>
            </>
          )}
        </DialogContent>
      </DialogRoot>

      <ManageRolesSheet user={user} roles={roles} cities={cities} open={manage} onOpenChange={setManage} onChanged={onChanged} />

      <AlertDialogRoot open={suspend !== null} onOpenChange={(v) => !v && setSuspend(null)}>
        <AlertDialogContent>
          <AlertDialogTitle>{suspend === 'SUSPEND' ? 'Suspend' : 'Reactivate'} {user.display_name ?? user.mobile}?</AlertDialogTitle>
          <AlertDialogDescription>
            {suspend === 'SUSPEND'
              ? 'Access and refresh tokens die immediately; sign-in is blocked until reactivated.'
              : 'The account can sign in again immediately.'}
          </AlertDialogDescription>
          {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
          <AlertDialogFooter>
            <AlertDialogCancel />
            <AlertDialogAction
              destructive={suspend === 'SUSPEND'}
              onClick={() => void run(
                () => suspend === 'SUSPEND' ? suspendUser(BFF, '', user.id) : reactivateUser(BFF, '', user.id),
                suspend === 'SUSPEND' ? 'User suspended' : 'User reactivated',
              )}>
              Confirm
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialogRoot>
    </>
  );
}

function ManageRolesSheet({
  user,
  roles,
  cities,
  open,
  onOpenChange,
  onChanged,
}: {
  user: AdminUser;
  roles: Role[];
  cities: AdminCity[];
  open: boolean;
  onOpenChange: (v: boolean) => void;
  onChanged: () => void;
}) {
  const [role, setRole] = useState('');
  const [city, setCity] = useState(GLOBAL);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  async function act(fn: () => Promise<unknown>, done: string) {
    if (busy) return;
    setError('');
    setBusy(true);
    try {
      await fn();
      toast.success(done);
      setReason('');
      onChanged();
    } catch (e) {
      setError(MESSAGES[code(e)] ?? `Failed (${code(e)})`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <SheetRoot open={open} onOpenChange={onOpenChange}>
      <SheetContent className="overflow-y-auto sm:max-w-md">
        <SheetTitle>Manage roles</SheetTitle>
        <SheetDescription>{user.display_name ?? user.mobile} — grants take effect on the next request.</SheetDescription>
        <div className="mt-6 grid gap-2">
          {user.bindings.length === 0 ? <p className="text-sm text-muted-foreground">No grants.</p> : null}
          {user.bindings.map((b: AdminUserBinding) => (
            <div key={b.id} className="flex items-center justify-between rounded-md border border-border px-3 py-2">
              <span className="flex items-center gap-2">
                <Badge variant="primary">{b.role_key}</Badge>
                {b.city_name ? <Badge variant="info">{b.city_name}</Badge> : <Badge variant="outline">GLOBAL</Badge>}
              </span>
              <Button size="sm" variant="ghost" loading={busy}
                onClick={() => {
                  if (!window.confirm(`Revoke ${b.role_key}${b.city_name ? ` (${b.city_name})` : ''} from ${user.display_name ?? user.mobile}?`)) return;
                  void act(() => revokeRoleBinding(BFF, '', b.id, reason.trim() ? { reason: reason.trim() } : {}), 'Grant removed');
                }}>
                Remove
              </Button>
            </div>
          ))}
        </div>
        <div className="mt-6 grid gap-2">
          <p className="text-sm font-medium">Add grant</p>
          <SelectRoot value={role} onValueChange={setRole}>
            <SelectTrigger><SelectValue placeholder="Role" /></SelectTrigger>
            <SelectContent><SelectViewport>
              {roles.map((r) => <SelectItem key={r.key} value={r.key}>{r.key}</SelectItem>)}
            </SelectViewport></SelectContent>
          </SelectRoot>
          <Input placeholder="Reason (recorded in audit, max 500)" maxLength={500} value={reason} onChange={(e) => setReason(e.target.value)} />
          <SelectRoot value={city} onValueChange={setCity}>
            <SelectTrigger><SelectValue placeholder="Scope" /></SelectTrigger>
            <SelectContent><SelectViewport>
              <SelectItem value={GLOBAL}>All cities</SelectItem>
              {cities.map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}
            </SelectViewport></SelectContent>
          </SelectRoot>
          <Button variant="secondary" disabled={!role} loading={busy}
            onClick={() => {
              if (!window.confirm(`Grant ${role}${city === GLOBAL ? ' (GLOBAL)' : ''} to ${user.display_name ?? user.mobile}?`)) return;
              void act(
                () => grantRole(BFF, '', user.id, { role_key: role, ...(city === GLOBAL ? {} : { city_id: city }), ...(reason.trim() ? { reason: reason.trim() } : {}) } as UserGrant),
                'Grant added',
              );
            }}>
            Add grant
          </Button>
        </div>
        {error ? <p role="alert" className="mt-3 text-sm text-destructive">{error}</p> : null}
      </SheetContent>
    </SheetRoot>
  );
}
