'use client';
import { createContext, useContext, useId, type ReactNode } from 'react';
import { cn } from '../lib/cn';
import { Label } from './label';

const FieldCtx = createContext<{ id: string; error?: string }>({ id: '' });

/** Label + control + hint/error wired for a11y. `error` maps ApiError.fields[k]. */
export function FormField({ label, error, hint, children, className }: {
  label: string; error?: string; hint?: string; children: ReactNode; className?: string;
}) {
  const id = useId();
  return (
    <FieldCtx.Provider value={{ id, error }}>
      <div className={cn('grid gap-1.5', className)}>
        <Label htmlFor={id}>{label}</Label>
        {children}
        {error ? <p id={`${id}-error`} role="alert" className="text-xs text-destructive">{error}</p>
          : hint ? <p className="text-xs text-muted-foreground">{hint}</p> : null}
      </div>
    </FieldCtx.Provider>
  );
}

/** Wrap an input so it inherits the field id + invalid state. */
export function useFieldProps() {
  const { id, error } = useContext(FieldCtx);
  return { id, 'aria-invalid': error ? true : undefined, 'aria-describedby': error ? `${id}-error` : undefined };
}
