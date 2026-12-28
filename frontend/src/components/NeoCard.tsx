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

/*
  Material 3 card, radius 16dp, matching the shape used across the Android app
  (TopBlockedSection, DnsProviderCard, HomeBlockRateCard all use
  RoundedCornerShape(16.dp)).
*/
const VARIANTS: Record<CardVariant, string> = {
  elevated: 'bg-[#161b22] m3-elev-1',
  filled: 'bg-[#21262d]',
  outlined: 'bg-[#161b22] border border-[#30363d]',
  tonal: 'bg-[#163822]',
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
    <section className={`overflow-hidden rounded-2xl ${VARIANTS[variant]} ${className}`}>
      {hasHeader ? (
        <header className="flex items-start justify-between gap-3 px-4 pt-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              {title ? (
                <h2 className="truncate text-[15px] font-semibold leading-6 text-[#f0f6fc]">{title}</h2>
              ) : null}
              {badge}
            </div>
            {subtitle ? (
              <p className="mt-0.5 text-[12px] leading-4 text-[#8b949e]">{subtitle}</p>
            ) : null}
          </div>
          {headerAction ? <div className="shrink-0">{headerAction}</div> : null}
        </header>
      ) : null}
      <div className={noPadding ? 'pb-2' : 'px-4 pb-4 pt-3'}>{children}</div>
    </section>
  );
};
