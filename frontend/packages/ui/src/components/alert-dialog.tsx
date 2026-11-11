'use client';
import * as AlertDialog from '@radix-ui/react-alert-dialog';
import type { ComponentPropsWithoutRef } from 'react';
import { cn } from '../lib/cn';
import { Button } from './button';

export const AlertDialogRoot = AlertDialog.Root;
export const AlertDialogTrigger = AlertDialog.Trigger;

export function AlertDialogContent({ className, ...props }: ComponentPropsWithoutRef<typeof AlertDialog.Content>) {
  return (
    <AlertDialog.Portal>
      <AlertDialog.Overlay className="fixed inset-0 z-50 bg-black/50 data-[state=open]:animate-in data-[state=open]:fade-in" />
      <AlertDialog.Content
        className={cn('fixed left-1/2 top-1/2 z-50 grid w-full max-w-md -translate-x-1/2 -translate-y-1/2 gap-4 rounded-lg border border-border bg-card p-6 shadow-lg', className)}
        {...props}
      />
    </AlertDialog.Portal>
  );
}
export const AlertDialogTitle = (p: ComponentPropsWithoutRef<typeof AlertDialog.Title>) => (
  <AlertDialog.Title className={cn('text-lg font-semibold', p.className)} {...p} />
);
export const AlertDialogDescription = (p: ComponentPropsWithoutRef<typeof AlertDialog.Description>) => (
  <AlertDialog.Description className={cn('text-sm text-muted-foreground', p.className)} {...p} />
);
export function AlertDialogFooter({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
  return <div className={cn('flex justify-end gap-2', className)} {...props} />;
}
export const AlertDialogCancel = ({ children, ...rest }: ComponentPropsWithoutRef<typeof AlertDialog.Cancel>) => (
  <AlertDialog.Cancel asChild {...rest}><Button variant="secondary">{children ?? 'Cancel'}</Button></AlertDialog.Cancel>
);
export const AlertDialogAction = ({ destructive, children, ...p }: ComponentPropsWithoutRef<typeof AlertDialog.Action> & { destructive?: boolean }) => (
  <AlertDialog.Action asChild {...p}><Button variant={destructive ? 'destructive' : 'primary'}>{children}</Button></AlertDialog.Action>
);
