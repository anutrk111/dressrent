'use client';
import * as Switch from '@radix-ui/react-switch';
import type { ComponentPropsWithoutRef } from 'react';
import { cn } from '../lib/cn';

export const SwitchRoot = ({ className, ...props }: ComponentPropsWithoutRef<typeof Switch.Root>) => (
  <Switch.Root
    className={cn('inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border-2 border-transparent bg-input transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 data-[state=checked]:bg-primary', className)}
    {...props}
  >
    <Switch.Thumb className="block size-4 translate-x-0.5 rounded-full bg-background shadow transition-transform data-[state=checked]:translate-x-[18px]" />
  </Switch.Root>
);
