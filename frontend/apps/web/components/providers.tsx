'use client';
import { ThemeProvider } from 'next-themes';
import { TooltipProvider, Toaster } from '@dressrent/ui';
import type { ReactNode } from 'react';
import type { Look } from '../lib/looks';
import { ConsentBanner } from './consent-banner';
import { ShopProvider } from './shop';

export function Providers({ children, looks }: { children: ReactNode; looks: Look[] }) {
  return (
    <ThemeProvider attribute="class" defaultTheme="light" enableSystem={false}>
      <TooltipProvider delayDuration={200}>
        <ShopProvider looks={looks}>
          {children}
          <ConsentBanner />
          <Toaster />
        </ShopProvider>
      </TooltipProvider>
    </ThemeProvider>
  );
}
