'use client';
import * as Checkbox from '@radix-ui/react-checkbox';
import { Check } from 'lucide-react';
import type { ComponentPropsWithoutRef } from 'react';
import { cn } from '../lib/cn';

export const CheckboxRoot = ({ className, ...props }: ComponentPropsWithoutRef<typeof Checkbox.Root>) => (
  <Checkbox.Root
    className={cn('flex size-4 shrink-0 items-center justify-center rounded-[4px] border border-input focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 data-[state=checked]:border-primary data-[state=checked]:bg-primary data-[state=checked]:text-primary-foreground', className)}
    {...props}
  >
    <Checkbox.Indicator><Check className="size-3.5" /></Checkbox.Indicator>
  </Checkbox.Root>
);
