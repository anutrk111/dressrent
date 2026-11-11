'use client';
import { Check, Copy } from 'lucide-react';
import { useState } from 'react';
import { cn } from '../lib/cn';

/** Mono ID with copy — truncated, full value on title/copy. */
export function IdChip({ value, className }: { value: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  const short = value.length > 12 ? `${value.slice(0, 8)}…` : value;
  return (
    <button
      type="button"
      title={`Copy ${value}`}
      className={cn('inline-flex items-center gap-1 rounded-sm bg-muted px-1.5 py-0.5 font-mono text-xs text-muted-foreground hover:text-foreground', className)}
      onClick={async () => {
        await navigator.clipboard.writeText(value).catch(() => {});
        setCopied(true);
        setTimeout(() => setCopied(false), 1200);
      }}
    >
      {short}
      {copied ? <Check className="size-3" /> : <Copy className="size-3" />}
    </button>
  );
}
