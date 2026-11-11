'use client';
import { getMe, listAdminUsers, listAuditEvents, listCities, listRoleBindings, listRoles } from '@dressrent/api-client';
import type { AdminCity, AdminUser, AuditEvent, Role, RoleBinding } from '@dressrent/api-client';
import { Badge, Button, Column, DataTable, DateTimeText, IdChip, Input, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger } from '@dressrent/ui';
import { Plus } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { CreateUserSheet } from '../../../../components/users/create-user-sheet';
import { UserRowActions } from '../../../../components/users/user-row-actions';
import { BFF } from '../../../../lib/session';

export default function Security() {
  const [users, setUsers] = useState<AdminUser[] | null>(null);
  const [bindings, setBindings] = useState<RoleBinding[] | null>(null);
  const [roles, setRoles] = useState<Role[] | null>(null);
  const [events, setEvents] = useState<AuditEvent[] | null>(null);
  const [cities, setCities] = useState<AdminCity[]>([]);
  const [me, setMe] = useState<{ user_id: string; is_admin: boolean; permissions: string[] } | null>(null);
  const [filter, setFilter] = useState('');
  const [error, setError] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const canManage = !!me && (me.is_admin || me.permissions.includes('users.manage'));
  const load = useCallback(() => {
    setError('');
    void Promise.all([
      listAdminUsers(BFF, ''),
      listRoleBindings(BFF, ''),
      listRoles(BFF, ''),
      listAuditEvents(BFF, '', filter || undefined),
      listCities(BFF, '').catch(() => ({ cities: [] as AdminCity[] })),
      getMe(BFF, '').catch(() => null),
    ])
      .then(([u, b, r, e, c, m]) => {
        setUsers(u.users);
        setBindings(b.bindings);
        setRoles(r.roles);
        setEvents(e.events);
        setCities(c.cities);
        if (m) setMe(m as { user_id: string; is_admin: boolean; permissions: string[] });
      })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, [filter]);
  useEffect(() => load(), [load]);
  const userCols: Column<AdminUser>[] = [
    { key: 'name', header: 'Name', cell: (u) => <span className="font-medium">{u.display_name ?? u.mobile}</span> },
    { key: 'mobile', header: 'Mobile', cell: (u) => <span className="font-mono text-xs">{u.mobile}</span> },
    { key: 'login', header: 'Login ID', cell: (u) => (u.login_id ? <span className="font-mono text-xs">{u.login_id}</span> : '—') },
    { key: 'admin', header: 'Access', cell: (u) => (
      <div className="flex flex-wrap gap-1">
        {u.is_admin ? <Badge variant="primary">ADMIN</Badge> : null}
        {u.password_must_change ? <Badge variant="warning">Must change password</Badge> : null}
      </div>
    ) },
    { key: 'roles', header: 'Roles', cell: (u) => <div className="flex flex-wrap gap-1">{u.roles.map((r) => <Badge key={r} variant="outline">{r}</Badge>)}</div> },
    { key: 'status', header: 'Status', cell: (u) => <StatusBadge state={u.status} /> },
    { key: 'created', header: 'Joined', cell: (u) => <DateTimeText iso={u.created_at} /> },
    { key: 'actions', header: '', cell: (u) => canManage ? <UserRowActions user={u} meId={me?.user_id ?? null} roles={roles ?? []} cities={cities} onChanged={load} /> : null },
  ];
  const grantCols: Column<RoleBinding>[] = [
    { key: 'user', header: 'User', cell: (b) => b.user_label },
    { key: 'role', header: 'Role', cell: (b) => <Badge variant="primary">{b.role_key}</Badge> },
    { key: 'scope', header: 'Scope', cell: (b) => b.city_name ? <Badge variant="info">{b.city_name}</Badge> : b.boutique_id ? <Badge variant="info">boutique</Badge> : <Badge variant="outline">GLOBAL</Badge> },
    { key: 'by', header: 'Granted by', cell: (b) => b.granted_by ? <IdChip value={b.granted_by} /> : '—' },
    { key: 'created', header: 'Granted', cell: (b) => <DateTimeText iso={b.created_at} /> },
  ];
  const roleCols: Column<Role>[] = [
    { key: 'key', header: 'Role', cell: (r) => <span className="font-mono text-xs font-medium">{r.key}</span> },
    { key: 'desc', header: 'Description', cell: (r) => r.description },
    { key: 'perms', header: 'Permissions', cell: (r) => (
      <div className="flex max-w-md flex-wrap gap-1">
        {r.permission_keys.length ? r.permission_keys.map((k) => <Badge key={k} variant="outline">{k}</Badge>) : <span className="text-muted-foreground">{r.permission_count}</span>}
      </div>
    ) },
    { key: 'members', header: 'Members', cell: (r) => r.member_count },
  ];
  const auditCols: Column<AuditEvent>[] = [
    { key: 'type', header: 'Event', cell: (e) => <span className="font-mono text-xs">{e.event_type}</span> },
    { key: 'actor', header: 'Actor', cell: (e) => e.actor_id ? <IdChip value={e.actor_id} /> : '—' },
    { key: 'agg', header: 'Aggregate', cell: (e) => e.aggregate_id ? <IdChip value={e.aggregate_id} /> : '—' },
    { key: 'created', header: 'At', cell: (e) => <DateTimeText iso={e.created_at} /> },
  ];
  return (
    <>
      <PageHeader
        title="Security & audit"
        description="Staff access, scoped grants and the append-only audit trail. Credentials and event payloads are never rendered."
        actions={canManage ? (
          <Button onClick={() => setCreateOpen(true)}><Plus className="size-4" /> New user</Button>
        ) : undefined}
      />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="users">
        <TabsList><TabsTrigger value="users">Users</TabsTrigger><TabsTrigger value="grants">Grants</TabsTrigger><TabsTrigger value="roles">Roles</TabsTrigger><TabsTrigger value="audit">Audit log</TabsTrigger></TabsList>
        <TabsContent value="users">
          <DataTable columns={userCols} rows={users} loading={users === null && !error} rowKey={(u) => u.id}
            empty={{ title: 'No staff users', hint: canManage ? 'Use + New user to create a staff account or promote a customer.' : 'Grant roles to convert a customer account into staff.' }} />
        </TabsContent>
        <TabsContent value="grants">
          <DataTable columns={grantCols} rows={bindings} loading={bindings === null && !error} rowKey={(b) => b.id}
            empty={{ title: 'No grants', hint: 'Grants carry city/boutique scope — GLOBAL rows apply everywhere.' }} />
        </TabsContent>
        <TabsContent value="roles">
          <DataTable columns={roleCols} rows={roles} loading={roles === null && !error} rowKey={(r) => r.key}
            empty={{ title: 'No roles' }} />
        </TabsContent>
        <TabsContent value="audit">
          <div className="mb-3 max-w-xs"><Input placeholder="Filter by event type" value={filter} onChange={(e) => setFilter(e.target.value)} /></div>
          <DataTable columns={auditCols} rows={events} loading={events === null && !error} rowKey={(e) => e.id}
            empty={{ title: 'No events', hint: filter ? `No "${filter}" events` : 'Audit events appear as actions happen' }} />
        </TabsContent>
      </TabsRoot>
      <CreateUserSheet open={createOpen} onOpenChange={setCreateOpen} onCreated={load} />
    </>
  );
}
