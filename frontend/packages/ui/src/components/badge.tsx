import type { HTMLAttributes } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn';

const badgeVariants = cva(
  'inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs font-medium',
  {
    variants: {
      variant: {
        default: 'border-transparent bg-secondary text-secondary-foreground',
        primary: 'border-transparent bg-primary/10 text-primary',
        success: 'border-transparent bg-success/10 text-success',
        warning: 'border-transparent bg-warning/15 text-warning',
        destructive: 'border-transparent bg-destructive/10 text-destructive',
        info: 'border-transparent bg-info/10 text-info',
        outline: 'border-border text-muted-foreground',
      },
    },
    defaultVariants: { variant: 'default' },
  },
);

export interface BadgeProps extends HTMLAttributes<HTMLSpanElement>, VariantProps<typeof badgeVariants> {}

export function Badge({ className, variant, ...props }: BadgeProps) {
  return <span className={cn(badgeVariants({ variant }), className)} {...props} />;
}

/** Domain-state → badge variant map. Keep exhaustive per surface; unknown falls back. */
const STATE_VARIANTS: Record<string, BadgeProps['variant']> = {
  ACTIVE: 'success', APPROVED: 'success', CONFIRMED: 'success', COMPLETED: 'success', PAID: 'success', CAPTURED: 'success', READY: 'success', DONE: 'success', SUCCEEDED: 'success',
  PENDING: 'warning', HELD: 'warning', PROCESSING: 'warning', RESERVED: 'warning', EXECUTING: 'warning', NEEDS_INFORMATION: 'warning', PROVISIONAL: 'warning', RETRYABLE: 'warning',
  REJECTED: 'destructive', CANCELLED: 'destructive', FAILED: 'destructive', EXPIRED: 'destructive', DEAD: 'destructive', QUARANTINED: 'destructive', REFUNDED: 'info',
  UNKNOWN: 'outline', RECONCILING: 'info', DISPATCHED: 'info', SCHEDULED: 'info', IN_PROGRESS: 'info',
};

export function StatusBadge({ state, className }: { state: string; className?: string }) {
  return <Badge variant={STATE_VARIANTS[state.toUpperCase()] ?? 'outline'} className={className}>{state.replaceAll('_', ' ')}</Badge>;
}
