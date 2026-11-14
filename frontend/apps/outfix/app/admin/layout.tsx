'use client';
import { useEffect, useState, type ReactNode } from 'react';
import Link from 'next/link';
import Image from 'next/image';
import { usePathname, useRouter } from 'next/navigation';
import { adminApi } from '../../lib/api';

const NAV: { href: string; label: string; icon: string; perm?: string }[] = [
  { href: '/admin', label: 'Dashboard', icon: '▦' },
  { href: '/admin/catalog', label: 'Catalog', icon: '▣' },
  { href: '/admin/orders', label: 'Orders', icon: '⇄' },
  { href: '/admin/inventory', label: 'Inventory', icon: '▤' },
  { href: '/admin/deposits', label: 'Deposits', icon: '₹' },
  { href: '/admin/audit', label: 'Audit log', icon: '≡' },
  { href: '/admin/reviews', label: 'Reviews', icon: '★' },
  { href: '/admin/alterations', label: 'Alterations', icon: '✂' },
  { href: '/admin/password', label: 'Password', icon: '🔑' },
  { href: '/admin/users', label: 'Users', icon: '◉', perm: 'users.manage' },
];

export default function AdminLayout({ children }: { children: ReactNode }) {
  const router = useRouter();
  const pathname = usePathname();
  const [ready, setReady] = useState(false);
  const [perms, setPerms] = useState<string[]>([]);

  useEffect(() => {
    if (pathname === '/admin/login') { setReady(true); return; }
    // session lives in an HttpOnly cookie — probe it via /admin/me
    adminApi.me()
      .then(m => { setPerms(m.permissions); setReady(true); })
      .catch(() => { setReady(true); router.replace('/admin/login'); });
  }, [pathname, router]);

  if (!ready) return <main className="wrap" style={{ padding: '60px 20px' }}><p className="muted">Loading console…</p></main>;
  if (pathname === '/admin/login') return <>{children}</>;

  return (
    <div className="console">
      <aside className="console-side">
        <div className="console-brand">
          <Image src="/assets/brand/outfix-icon.png" alt="Outfix" width={30} height={30} />
          <span>Ops Console</span>
        </div>
        <nav className="console-nav">
          {NAV.filter(n => n.perm === undefined || perms.includes(n.perm) || perms.includes('*')).map(n => (
            <Link key={n.href} href={n.href} className={pathname === n.href ? 'on' : ''}>
              <span aria-hidden>{n.icon}</span><span className="lbl">{n.label}</span>
            </Link>
          ))}
        </nav>
        <div style={{ marginTop: 'auto', borderTop: '1px solid var(--line)', paddingTop: 12 }}>
          <Link href="/" style={{ display: 'block', padding: '8px 12px', fontSize: 13, color: 'var(--muted)' }}>← Storefront</Link>
          <button className="chip" style={{ margin: '8px 12px', fontSize: 12 }} onClick={() => { void fetch('/api/admin-session', { method: 'DELETE' }).catch(() => {}); router.replace('/admin/login'); }}>Sign out</button>
        </div>
      </aside>
      <div className="console-main">{children}</div>
    </div>
  );
}
