'use client';
import { ThemeProvider } from 'next-themes';
import { TooltipProvider, Toaster } from '@dressrent/ui';
import type { ReactNode } from 'react';
import { ConsentBanner } from './consent-banner';

export function Providers({ children }: { children: ReactNode }) {
  return (
    <ThemeProvider attribute="class" defaultTheme="system" enableSystem>
      <TooltipProvider delayDuration={200}>
        {children}
        <ConsentBanner />
        <Toaster />
      </TooltipProvider>
    </ThemeProvider>
  );
}
