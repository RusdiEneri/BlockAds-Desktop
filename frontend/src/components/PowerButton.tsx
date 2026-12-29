import React from 'react';

export type PowerState = 'active' | 'loopback' | 'connecting' | 'stopping' | 'off';

const RING_VAR: Record<PowerState, string> = {
  active: 'var(--color-primary)',
  loopback: 'var(--color-warn)',
  connecting: 'var(--color-info)',
  stopping: 'var(--color-warn)',
  off: 'var(--color-danger)',
};

interface PowerButtonProps {
  state: PowerState;
  onClick: () => void;
  disabled?: boolean;
  label: string;
  blockRate?: number;
}

const TICK_COUNT = 36;

/*
  Precision tick-ring power dial. The 36 ticks act as a live radial gauge reflecting
  the real block rate when protection is active, with glow limited strictly to this
  single focal element (R-13). No endless idle pulse (MOTION 1).
*/
export const PowerButton: React.FC<PowerButtonProps> = ({
  state,
  onClick,
  disabled,
  label,
  blockRate = 0,
}) => {
  const accent = RING_VAR[state];
  const active = state === 'active';
  const loopback = state === 'loopback';
  const busy = state === 'connecting' || state === 'stopping';
  const clampedRate = Math.max(0, Math.min(100, blockRate));
  const litTicks = active || loopback ? Math.max(1, Math.round((clampedRate / 100) * TICK_COUNT)) : 0;
  const glow = `color-mix(in srgb, ${accent} 20%, transparent)`;

  return (
    <div className="relative flex h-[224px] w-[224px] items-center justify-center">
      <svg
        viewBox="0 0 224 224"
        className="pointer-events-none absolute inset-0 h-full w-full"
        aria-hidden="true"
      >
        <circle
          cx="112"
          cy="112"
          r="98"
          fill="none"
          style={{ stroke: 'var(--color-border)' }}
          strokeWidth="1"
        />
        {Array.from({ length: TICK_COUNT }).map((_, i) => {
          const angle = (i * 360) / TICK_COUNT - 90;
          const isMajor = i % 9 === 0;
          const isLit = i < litTicks;
          const r1 = isMajor ? 100 : 102;
          const r2 = isMajor ? 110 : 109;
          const rad = (angle * Math.PI) / 180;
          const x1 = 112 + r1 * Math.cos(rad);
          const y1 = 112 + r1 * Math.sin(rad);
          const x2 = 112 + r2 * Math.cos(rad);
          const y2 = 112 + r2 * Math.sin(rad);
          return (
            <line
              key={i}
              x1={x1.toFixed(1)}
              y1={y1.toFixed(1)}
              x2={x2.toFixed(1)}
              y2={y2.toFixed(1)}
              strokeWidth={isMajor ? 2.2 : 1.5}
              strokeLinecap="round"
              style={{
                stroke: isLit ? accent : 'var(--color-border-strong)',
                opacity: isLit ? 0.95 : 0.65,
                transition: 'stroke 200ms ease, opacity 200ms ease',
              }}
            />
          );
        })}
      </svg>

      <button
        type="button"
        onClick={onClick}
        disabled={disabled || busy}
        aria-label={label}
        aria-pressed={active || loopback}
        className="relative flex h-[152px] w-[152px] flex-col items-center justify-center gap-1 rounded-full border-[2px] bg-[var(--color-surface)] transition-transform duration-150 hover:scale-[1.02] active:scale-[0.97] focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-[var(--color-primary)] disabled:cursor-progress"
        style={{
          borderColor: accent,
          color: accent,
          boxShadow: `0 0 32px ${glow}, inset 0 0 22px ${glow}`,
        }}
      >
        {busy ? (
          <span
            aria-hidden="true"
            className="h-10 w-10 animate-spin rounded-full border-[3px] border-current border-t-transparent"
          />
        ) : (
          <>
            <svg
              viewBox="0 0 24 24"
              className="h-10 w-10"
              fill="none"
              stroke="currentColor"
              strokeWidth="2.2"
              aria-hidden="true"
            >
              <path d="M12 3v8.5" strokeLinecap="round" />
              <path d="M18.4 6.6a9 9 0 1 1-12.8 0" strokeLinecap="round" />
            </svg>
            <span className="mono-data text-[11px] font-medium text-[var(--color-on-surface-variant)]">
              {active || loopback ? `${clampedRate.toFixed(1)}%` : 'OFF'}
            </span>
          </>
        )}
      </button>
    </div>
  );
};
