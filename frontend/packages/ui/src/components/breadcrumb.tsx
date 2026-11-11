import { ChevronRight } from 'lucide-react';
import type { ComponentType, ReactNode } from 'react';
import { cn } from '../lib/cn';

export interface Crumb { label: string; href?: string }
type LinkLike = ComponentType<{ href: string; className?: string; children: ReactNode }>;
const Anchor: LinkLike = ({ href, className, children }) => <a href={href} className={className}>{children}</a>;

/** Pass your framework Link (e.g. next/link) via `Link` for SPA nav. */
export function Breadcrumb({ items, Link = Anchor, className }: { items: Crumb[]; Link?: LinkLike; className?: string }) {
  return (
    <nav aria-label="Breadcrumb" className={cn('flex items-center gap-1 text-sm text-muted-foreground', className)}>
      {items.map((c, i) => (
        <span key={i} className="flex items-center gap-1">
          {i > 0 ? <ChevronRight className="size-3.5" aria-hidden /> : null}
          {c.href && i < items.length - 1 ? (
            <Link href={c.href} className="hover:text-foreground">{c.label}</Link>
          ) : (
            <span className={i === items.length - 1 ? 'text-foreground' : undefined} aria-current={i === items.length - 1 ? 'page' : undefined}>{c.label}</span>
          )}
        </span>
      ))}
    </nav>
  );
}
