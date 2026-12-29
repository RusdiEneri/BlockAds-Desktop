import React from 'react';

type CardVariant = 'elevated' | 'filled' | 'outlined' | 'tonal';

interface NeoCardProps {
  children: React.ReactNode;
  title?: string;
  subtitle?: string;
  badge?: React.ReactNode;
  headerAction?: React.ReactNode;
  className?: string;
  noPadding?: boolean;
  variant?: CardVariant;
}

const VARIANTS: Record<CardVariant, string> = {
  elevated: 'panel',
  filled: 'rounded-[14px] border border-[var(--color-border)] bg-[var(--color-surface-elevated)]',
  outlined: 'rounded-[14px] border border-[var(--color-border)] bg-transparent',
  tonal:
    'rounded-[14px] border border-[var(--color-primary-border)] bg-[var(--color-primary-container)]',
};

export const NeoCard: React.FC<NeoCardProps> = ({
  children,
  title,
  subtitle,
  badge,
  headerAction,
  className = '',
  noPadding = false,
  variant = 'elevated',
}) => {
  const hasHeader = Boolean(title || badge || headerAction);

  return (
    <section className={`overflow-hidden ${VARIANTS[variant]} ${className}`}>
      {hasHeader ? (
        <header className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--color-border)] px-5 py-3.5">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              {title ? (
                <h2 className="truncate text-[14px] font-semibold leading-5 text-[var(--color-on-surface)]">
                  {title}
                </h2>
              ) : null}
              {badge}
            </div>
            {subtitle ? (
              <p className="mt-0.5 text-[12px] leading-4 text-[var(--color-on-surface-variant)]">
                {subtitle}
              </p>
            ) : null}
          </div>
          {headerAction ? <div className="shrink-0">{headerAction}</div> : null}
        </header>
      ) : null}
      <div className={noPadding ? '' : 'px-5 py-4'}>{children}</div>
    </section>
  );
};
