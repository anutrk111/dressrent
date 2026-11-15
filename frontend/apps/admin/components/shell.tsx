'use client';
import Image from 'next/image';
import Link from 'next/link';
import { usePathname, useRouter } from 'next/navigation';
import { LogOut, PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { useState } from 'react';
import { Badge, Button, CommandPalette, ThemeToggle, cn, type PaletteItem } from '@dressrent/ui';
import { NAV } from '../lib/nav';
import { signOut } from '../lib/session';


export function AppShell({ permissions, isAdmin, mobile, children }: {
  permissions: string[]; isAdmin: boolean; mobile: string; children: React.ReactNode;
}) {
  const pathname = usePathname();
  const router = useRouter();
  const [collapsed, setCollapsed] = useState(false);
  const has = (scope?: string) => !scope || isAdmin || permissions.includes(scope);
  const groups = NAV.map((g) => ({ ...g, items: g.items.filter((i) => has(i.scope)) })).filter((g) => g.items.length > 0);
  const palette: PaletteItem[] = groups.flatMap((g) =>
    g.items.map((i) => ({ label: i.label, href: i.href, group: g.label })),
  );
  return (
    <div className="flex min-h-dvh bg-surface">
      <aside className={cn('flex shrink-0 flex-col border-r border-border bg-sidebar transition-[width] duration-200', collapsed ? 'w-14' : 'w-60')}>
        <div className="flex h-14 items-center justify-between border-b border-border px-3">
          {collapsed ? (
            <Image src="/brand/outfix-icon.png" alt="Outfix" width={28} height={28} className="rounded-md" />
          ) : (
            <span className="flex items-center gap-2">
              <Image src="/brand/outfix-icon.png" alt="" width={28} height={28} className="rounded-md" />
              <span className="text-sm font-semibold tracking-tight">Outfix Ops</span>
            </span>
          )}
          <Button variant="ghost" size="icon" aria-label="Toggle sidebar" onClick={() => setCollapsed((c) => !c)}>
            {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
          </Button>
        </div>
        <nav className="flex-1 overflow-y-auto p-2">
          {groups.map((g) => (
            <div key={g.label} className="mb-4">
              {!collapsed && <p className="mb-1 px-2 text-xs font-medium uppercase tracking-wide text-sidebar-muted">{g.label}{g.sub ? <span className="ml-1 font-normal normal-case text-sidebar-muted/70">· {g.sub}</span> : null}</p>}
              {g.items.map((i) => {
                const candidates = palette
                  .map((x) => x.href)
                  .filter((h): h is string => !!h && (pathname === h || pathname.startsWith(h + '/')));
                const longest = candidates.reduce((m, h) => Math.max(m, h.length), 0);
                const active = i.href === '/' ? pathname === '/' : (pathname === i.href || pathname.startsWith(i.href + '/')) && i.href.length === longest;
                const Icon = i.icon;
                return (
                  <Link
                    key={i.href}
                    href={i.href}
                    title={i.label}
                    className={cn(
                      'mb-0.5 flex items-center gap-2 rounded-md px-2 py-1.5 text-sm text-sidebar-foreground hover:bg-sidebar-accent',
                      active && 'bg-sidebar-accent font-medium text-foreground',
                      collapsed && 'justify-center px-0',
                    )}
                  >
                    <Icon className="size-4 shrink-0" />
                    {!collapsed && i.label}
                  </Link>
                );
              })}
            </div>
          ))}
        </nav>
        <div className="border-t border-border p-2">
          <Link href="/legacy" className={cn('flex items-center gap-2 rounded-md px-2 py-1.5 text-xs text-sidebar-muted hover:bg-sidebar-accent', collapsed && 'justify-center')}>
            {collapsed ? '·' : 'Legacy workspace'}
          </Link>
        </div>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 items-center justify-between border-b border-border bg-card px-4">
          <div className="flex items-center gap-3">
            <Badge variant="outline" className="font-mono text-xs">{process.env.NEXT_PUBLIC_APP_ENV ?? 'dev'}</Badge>
            <kbd className="hidden rounded-md border border-border bg-muted px-2 py-1 text-xs text-muted-foreground sm:block">⌘K</kbd>
          </div>
          <div className="flex items-center gap-1">
            <ThemeToggle />
            <Button variant="ghost" size="icon" aria-label="Sign out" title={`Sign out ${mobile}`}
              onClick={() => void signOut().then(() => location.assign('/login'))}>
              <LogOut />
            </Button>
          </div>
        </header>
        <main className="min-w-0 flex-1 p-6">{children}</main>
      </div>
      <CommandPalette items={palette} navigate={router.push} />
    </div>
  );
}
