'use client';
import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { cn } from '@dressrent/ui';
import { NAV } from '../lib/nav';
import { signOut } from '../lib/session';

export function AppShell({ children }: {
  permissions: string[];
  isAdmin: boolean;
  mobile: string;
  children: React.ReactNode;
}) {
  const pathname = usePathname();
  return (
    <div className="flex min-h-dvh bg-[#f3eee6] text-[#1c1917]">
      <aside className="flex w-[232px] shrink-0 flex-col bg-[#161311] text-[#f4efe8]">
        <div className="flex items-center gap-2 px-5 pt-6 pb-7">
          <span className="text-[22px] font-semibold tracking-tight">Outfi<span className="text-[#e23b57]">X</span></span>
          <span className="rounded-full bg-[#c6a15a] px-1.5 py-0.5 text-[9px] font-bold tracking-[0.08em] text-[#1a140c]">ADMIN</span>
        </div>
        <nav className="flex flex-1 flex-col gap-1 px-3" aria-label="Control panel">
          {NAV.map((item) => {
            const active = item.href === '/' ? pathname === '/' : pathname === item.href || pathname.startsWith(`${item.href}/`);
            const Icon = item.icon;
            return (
              <Link
                key={item.href}
                href={item.href}
                className={cn(
                  'flex items-center gap-3 rounded-xl px-3 py-2.5 text-[14px] text-[#f3ece4]',
                  active ? 'bg-[#8d234c] font-medium text-white' : 'hover:bg-white/10',
                )}
              >
                <Icon className="size-[18px] shrink-0" />
                <span className="min-w-0 flex-1 truncate">{item.label}</span>
                {item.badge ? <span className="grid size-5 place-items-center rounded-full bg-[#e2b15a] text-[11px] font-semibold text-[#1a140c]">{item.badge}</span> : null}
              </Link>
            );
          })}
        </nav>
        <button
          type="button"
          className="m-3 rounded-lg px-3 py-2 text-left text-xs text-[#c8bfb6] hover:bg-white/10"
          onClick={() => void signOut().then(() => location.assign('/login'))}
        >
          Sign out
        </button>
      </aside>
      <main className="min-w-0 flex-1 px-6 py-5">{children}</main>
    </div>
  );
}
