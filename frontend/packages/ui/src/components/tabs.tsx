'use client';
import * as Tabs from '@radix-ui/react-tabs';
import type { ComponentPropsWithoutRef } from 'react';
import { cn } from '../lib/cn';

export const TabsRoot = Tabs.Root;

export const TabsList = ({ className, ...props }: ComponentPropsWithoutRef<typeof Tabs.List>) => (
  <Tabs.List className={cn('inline-flex h-9 items-center gap-1 rounded-md bg-muted p-1', className)} {...props} />
);
export const TabsTrigger = ({ className, ...props }: ComponentPropsWithoutRef<typeof Tabs.Trigger>) => (
  <Tabs.Trigger
    className={cn('inline-flex items-center justify-center rounded-sm px-3 py-1 text-sm font-medium text-muted-foreground transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 data-[state=active]:bg-card data-[state=active]:text-foreground data-[state=active]:shadow-xs', className)}
    {...props}
  />
);
export const TabsContent = ({ className, ...props }: ComponentPropsWithoutRef<typeof Tabs.Content>) => (
  <Tabs.Content className={cn('mt-4 focus-visible:outline-none', className)} {...props} />
);
