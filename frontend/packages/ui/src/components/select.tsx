'use client';
import * as Select from '@radix-ui/react-select';
import { Check, ChevronDown } from 'lucide-react';
import type { ComponentPropsWithoutRef } from 'react';
import { cn } from '../lib/cn';

export const SelectRoot = Select.Root;
export const SelectValue = Select.Value;
export const SelectGroup = Select.Group;

export const SelectTrigger = ({ className, children, ...props }: ComponentPropsWithoutRef<typeof Select.Trigger>) => (
  <Select.Trigger
    className={cn('flex h-9 w-full items-center justify-between gap-2 rounded-md border border-input bg-transparent px-3 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 [&>span]:truncate', className)}
    {...props}
  >
    {children}
    <Select.Icon><ChevronDown className="size-4 text-muted-foreground" /></Select.Icon>
  </Select.Trigger>
);

export const SelectContent = ({ className, ...props }: ComponentPropsWithoutRef<typeof Select.Content>) => (
  <Select.Portal>
    <Select.Content
      className={cn('z-50 max-h-72 min-w-[var(--radix-select-trigger-width)] overflow-hidden rounded-md border border-border bg-popover text-popover-foreground shadow-md', className)}
      position="popper"
      {...props}
    />
  </Select.Portal>
);
export const SelectViewport = Select.Viewport;

export const SelectItem = ({ className, children, ...props }: ComponentPropsWithoutRef<typeof Select.Item>) => (
  <Select.Item
    className={cn('relative flex cursor-pointer select-none items-center rounded-sm px-2 py-1.5 pl-8 text-sm outline-none focus:bg-muted data-[disabled]:pointer-events-none data-[disabled]:opacity-50', className)}
    {...props}
  >
    <span className="absolute left-2 flex size-4 items-center justify-center">
      <Select.ItemIndicator><Check className="size-4" /></Select.ItemIndicator>
    </span>
    <Select.ItemText>{children}</Select.ItemText>
  </Select.Item>
);
