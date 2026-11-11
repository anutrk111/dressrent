'use client';
import { forwardRef, type ComponentRef, type ComponentPropsWithoutRef } from 'react';
import * as Sep from '@radix-ui/react-separator';
import { cn } from '../lib/cn';

export const Separator = forwardRef<ComponentRef<typeof Sep.Root>, ComponentPropsWithoutRef<typeof Sep.Root>>(
  ({ className, orientation = 'horizontal', ...props }, ref) => (
    <Sep.Root
      ref={ref}
      orientation={orientation}
      className={cn('shrink-0 bg-border', orientation === 'horizontal' ? 'h-px w-full' : 'h-full w-px', className)}
      {...props}
    />
  ),
);
Separator.displayName = 'Separator';
