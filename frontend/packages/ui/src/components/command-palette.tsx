'use client';
import { Command } from 'cmdk';
import { Search } from 'lucide-react';
import { useCallback, useEffect, useState, type ReactNode } from 'react';

export interface PaletteItem {
  label: string;
  href?: string;
  onSelect?: () => void;
  group: string;
  icon?: ReactNode;
}

/** ⌘K palette — nav + quick actions. `navigate` is injected (e.g. router.push). */
export function CommandPalette({ items, navigate }: { items: PaletteItem[]; navigate: (href: string) => void }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setOpen((o) => !o);
      }
    };
    const onOpen = () => setOpen(true);
    document.addEventListener('keydown', onKey);
    document.addEventListener('outfix:command-palette', onOpen);
    return () => {
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('outfix:command-palette', onOpen);
    };
  }, []);
  const select = useCallback((item: PaletteItem) => {
    setOpen(false);
    if (item.href) navigate(item.href);
    item.onSelect?.();
  }, [navigate]);
  if (!open) return null;
  const groups = [...new Set(items.map((i) => i.group))];
  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center pt-[15vh]" role="presentation" onClick={() => setOpen(false)}>
      <div className="absolute inset-0 bg-black/40" aria-hidden />
      <Command
        className="relative w-full max-w-lg overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground shadow-xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2 border-b border-border px-3">
          <Search className="size-4 text-muted-foreground" />
          <Command.Input
            placeholder="Search modules and actions…"
            className="h-11 w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
          />
        </div>
        <Command.List className="max-h-80 overflow-y-auto p-1">
          <Command.Empty className="py-6 text-center text-sm text-muted-foreground">No results.</Command.Empty>
          {groups.map((g) => (
            <Command.Group key={g} heading={g} className="[&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:py-1.5 [&_[cmdk-group-heading]]:text-xs [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-muted-foreground">
              {items.filter((i) => i.group === g).map((i) => (
                <Command.Item
                  key={i.label}
                  value={i.label}
                  onSelect={() => select(i)}
                  className="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-2 text-sm aria-selected:bg-muted"
                >
                  {i.icon}
                  {i.label}
                </Command.Item>
              ))}
            </Command.Group>
          ))}
        </Command.List>
      </Command>
    </div>
  );
}
