'use client';
import { Toaster as Sonner } from 'sonner';

/** Token-styled toast host — mount once in providers. */
export function Toaster() {
  return (
    <Sonner
      position="bottom-right"
      toastOptions={{
        classNames: {
          toast: 'rounded-md border border-border bg-popover text-popover-foreground shadow-lg',
          title: 'text-sm font-medium',
          description: 'text-xs text-muted-foreground',
          error: '[&]:!border-destructive/40',
        },
      }}
    />
  );
}
export { toast } from 'sonner';
