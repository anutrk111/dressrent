import { Pressable, Text, View, ActivityIndicator, type PressableProps } from 'react-native';
import { cssInterop } from 'nativewind';
import type { ReactNode } from 'react';

const StyledText = cssInterop(Text, { className: 'style' });
const StyledView = cssInterop(View, { className: 'style' });
const StyledPressable = cssInterop(Pressable, { className: 'style' });

type Variant = 'primary' | 'secondary' | 'ghost' | 'destructive';
type Size = 'sm' | 'md' | 'lg';

const variants: Record<Variant, { bg: string; fg: string }> = {
  primary: { bg: 'bg-primary', fg: 'text-primary-foreground' },
  secondary: { bg: 'bg-secondary border border-border', fg: 'text-secondary-foreground' },
  ghost: { bg: 'bg-transparent', fg: 'text-foreground' },
  destructive: { bg: 'bg-destructive', fg: 'text-destructive-foreground' },
};
const sizes: Record<Size, string> = { sm: 'h-8 px-3', md: 'h-9 px-4', lg: 'h-11 px-6' };

export function AppButton({ variant = 'primary', size = 'md', loading, disabled, children, className = '', ...props }: {
  variant?: Variant; size?: Size; loading?: boolean; disabled?: boolean; children: ReactNode; className?: string;
} & Omit<PressableProps, 'children'>) {
  const v = variants[variant];
  return (
    <StyledPressable
      accessibilityRole="button"
      disabled={disabled || loading}
      className={`flex-row items-center justify-center gap-2 rounded-md ${sizes[size]} ${v.bg} ${disabled || loading ? 'opacity-50' : ''} ${className}`}
      {...props}
    >
      {loading ? <ActivityIndicator size="small" /> : null}
      <StyledText className={`text-sm font-medium ${v.fg}`}>{children}</StyledText>
    </StyledPressable>
  );
}

export function Card({ children, className = '' }: { children: ReactNode; className?: string }) {
  return <StyledView className={`rounded-lg border border-border bg-card p-4 ${className}`}>{children}</StyledView>;
}

export function AppText({ variant = 'body', className = '', children }: {
  variant?: 'body' | 'caption' | 'title' | 'display'; className?: string; children: ReactNode;
}) {
  const cls = { body: 'text-sm text-foreground', caption: 'text-xs text-muted-foreground', title: 'text-base font-semibold text-foreground', display: 'text-xl font-semibold text-foreground' }[variant];
  return <StyledText className={`${cls} ${className}`}>{children}</StyledText>;
}

const badgeVariant: Record<string, string> = {
  success: 'bg-success/10 text-success', warning: 'bg-warning/15 text-warning',
  destructive: 'bg-destructive/10 text-destructive', info: 'bg-info/10 text-info',
  default: 'bg-secondary text-secondary-foreground', outline: 'border border-border text-muted-foreground',
};
export function StatusBadge({ state }: { state: string }) {
  const v = /ACTIVE|APPROVED|CONFIRMED|COMPLETED|PAID|CAPTURED|SUCCEEDED|DONE/i.test(state) ? 'success'
    : /PENDING|HELD|PROCESSING|RESERVED|PROVISIONAL/i.test(state) ? 'warning'
    : /REJECTED|CANCELLED|FAILED|EXPIRED|DEAD/i.test(state) ? 'destructive' : 'outline';
  return (
    <StyledView className={`self-start rounded-full px-2 py-0.5 ${badgeVariant[v].split(' ')[0]}`}>
      <StyledText className={`text-xs font-medium ${badgeVariant[v].split(' ').slice(1).join(' ') || badgeVariant[v].split(' ')[1]}`}>{state.replaceAll('_', ' ')}</StyledText>
    </StyledView>
  );
}
