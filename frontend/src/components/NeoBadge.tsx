import React from 'react';

export type BadgeTone = 'active' | 'idle' | 'blocked' | 'info' | 'neutral' | 'warn';

const TONES: Record<BadgeTone, string> = {
  active:
    'border-[var(--color-ok-border)] bg-[var(--color-ok-container)] text-[var(--color-on-ok-container)]',
  idle:
    'border-[var(--color-error-border)] bg-[var(--color-error-container)] text-[var(--color-on-error-container)]',
  blocked:
    'border-[var(--color-error-border)] bg-[var(--color-error-container)] text-[var(--color-on-error-container)]',
  info:
    'border-[var(--color-info-border)] bg-[var(--color-info-container)] text-[var(--color-on-info-container)]',
  neutral:
    'border-[var(--color-border)] bg-[var(--color-surface-elevated)] text-[var(--color-on-surface-variant)]',
  warn:
    'border-[var(--color-warn-border)] bg-[var(--color-warn-container)] text-[var(--color-on-warn-container)]',
};

interface NeoBadgeProps {
  children: React.ReactNode;
  tone?: BadgeTone;
  className?: string;
}

export const NeoBadge: React.FC<NeoBadgeProps> = ({
  children,
  tone = 'neutral',
  className = '',
}) => (
  <span
    className={`inline-flex shrink-0 items-center rounded-[5px] border px-2 py-0.5 text-[11px] font-medium leading-4 tracking-[0.01em] ${TONES[tone]} ${className}`}
  >
    {children}
  </span>
);
