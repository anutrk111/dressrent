import { cn } from '../lib/cn';

/** INR money — paise → ₹ formatted en-IN. */
export function MoneyText({ paise, className }: { paise: number | null | undefined; className?: string }) {
  return (
    <span className={cn('tabular-nums', className)}>
      {paise == null ? '—' : `₹${(paise / 100).toLocaleString('en-IN', { maximumFractionDigits: 2 })}`}
    </span>
  );
}

/** IST-locale date+time. */
export function DateTimeText({ iso, className }: { iso: string | null | undefined; className?: string }) {
  if (!iso) return <span className="text-muted-foreground">—</span>;
  return (
    <span className={cn('tabular-nums', className)}>
      {new Date(iso).toLocaleString('en-IN', { dateStyle: 'medium', timeStyle: 'short' })}
    </span>
  );
}
