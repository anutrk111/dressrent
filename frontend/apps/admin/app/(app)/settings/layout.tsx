'use client';
import Link from 'next/link';
import { usePathname } from 'next/navigation';
import type { ReactNode } from 'react';
import { cn } from '@dressrent/ui';

const TABS = [
  { label: 'General', href: '/settings' },
  { label: 'WhatsApp setting', href: '/settings/whatsapp' },
] as const;

export default function SettingsLayout({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  return (
    <div className="grid gap-4">
      <nav aria-label="Settings sections" className="flex flex-wrap gap-2">
        {TABS.map((tab) => {
          const active =
            tab.href === '/settings'
              ? pathname === '/settings' || pathname === '/settings/'
              : pathname === tab.href || pathname.startsWith(`${tab.href}/`);
          return (
            <Link
              key={tab.href}
              href={tab.href}
              className={cn(
                'rounded-full px-4 py-2 text-sm transition-colors',
                active
                  ? 'bg-[#8d234c] font-medium text-white'
                  : 'bg-white text-[#6f6862] ring-1 ring-[#e6dfd4] hover:bg-[#f7f3ec]',
              )}
            >
              {tab.label}
            </Link>
          );
        })}
      </nav>
      {children}
    </div>
  );
}