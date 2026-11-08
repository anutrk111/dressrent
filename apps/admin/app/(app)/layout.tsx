'use client';
import { getMe } from '@dressrent/api-client';
import { TableSkeleton, EmptyState, Button } from '@dressrent/ui';
import { useRouter } from 'next/navigation';
import { useEffect, useState, type ReactNode } from 'react';
import { AppShell } from '../../components/shell';
import { BFF } from '../../lib/session';

type Me = { mobile: string; is_admin: boolean; permissions: string[] };

export default function AuthedLayout({ children }: { children: ReactNode }) {
  const router = useRouter();
  const [me, setMe] = useState<Me | null | 'denied'>(null);
  useEffect(() => {
    void getMe(BFF, '')
      .then((m) => (m.is_admin || m.permissions.length > 0 ? setMe(m as Me) : setMe('denied')))
      .catch(() => router.replace('/login'));
  }, [router]);
  if (me === null) {
    return <main className="p-6"><TableSkeleton rows={6} cols={3} /></main>;
  }
  if (me === 'denied') {
    return (
      <main className="p-6">
        <EmptyState
          title="No operations access"
          hint="Your account has no internal permission grants. Ask a Super Admin to grant a scoped role."
          action={<Button variant="secondary" onClick={() => router.replace('/login')}>Back to sign in</Button>}
        />
      </main>
    );
  }
  return <AppShell permissions={me.permissions} isAdmin={me.is_admin} mobile={me.mobile}>{children}</AppShell>;
}
