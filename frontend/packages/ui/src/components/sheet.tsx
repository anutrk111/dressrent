'use client';
import * as Dialog from '@radix-ui/react-dialog';
import { X } from 'lucide-react';
import type { ComponentPropsWithoutRef } from 'react';
import { cn } from '../lib/cn';

export const SheetRoot = Dialog.Root;
export const SheetTrigger = Dialog.Trigger;
export const SheetClose = Dialog.Close;

/** Right-side detail drawer — primary pattern for row → detail in admin. */
export function SheetContent({ className, children, side = 'right', ...props }: ComponentPropsWithoutRef<typeof Dialog.Content> & { side?: 'right' | 'left' }) {
  return (
    <Dialog.Portal>
      <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40 data-[state=open]:animate-in data-[state=open]:fade-in" />
      <Dialog.Content
        className={cn(
          'fixed inset-y-0 z-50 flex w-full max-w-md flex-col gap-4 border-border bg-card p-6 shadow-xl duration-200 data-[state=open]:animate-in overflow-y-auto',
          side === 'right' ? 'right-0 border-l data-[state=open]:slide-in-from-right' : 'left-0 border-r data-[state=open]:slide-in-from-left',
          className,
        )}
        {...props}
      >
        {children}
        <Dialog.Close className="absolute right-4 top-4 rounded-md p-1 text-muted-foreground hover:bg-muted" aria-label="Close">
          <X className="size-4" />
        </Dialog.Close>
      </Dialog.Content>
    </Dialog.Portal>
  );
}
export const SheetTitle = (p: ComponentPropsWithoutRef<typeof Dialog.Title>) => (
  <Dialog.Title className={cn('text-lg font-semibold', p.className)} {...p} />
);
export const SheetDescription = (p: ComponentPropsWithoutRef<typeof Dialog.Description>) => (
  <Dialog.Description className={cn('text-sm text-muted-foreground', p.className)} {...p} />
);
