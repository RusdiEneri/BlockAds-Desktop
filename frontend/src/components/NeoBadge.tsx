import React from 'react';

/*
  Status chip. The Android app renders these as Material 3 rounded containers
  (12dp) with a label colour pair, never as glowing capsules, so the shape here
  is a rounded rect and the tone only sets text/background contrast.
*/
export type BadgeTone = 'active' | 'idle' | 'blocked' | 'info' | 'neutral' | 'warn';

const TONES: Record<BadgeTone, string> = {
  active: 'bg-[#163822] text-[#86efac]',
  idle: 'bg-[#2b1d1d] text-[#fca5a5]',
  blocked: 'bg-[#3f1518] text-[#fca5a5]',
  info: 'bg-[#172b4d] text-[#93c5fd]',
  neutral: 'bg-[#21262d] text-[#8b949e]',
  warn: 'bg-[#3a2a10] text-[#ffc107]',
};

interface NeoBadgeProps {
  children: React.ReactNode;
  tone?: BadgeTone;
  className?: string;
}

export const NeoBadge: React.FC<NeoBadgeProps> = ({ children, tone = 'neutral', className = '' }) => (
  <span
    className={`inline-flex shrink-0 items-center rounded-xl px-2.5 py-1 text-[11px] font-semibold leading-4 tracking-[0.02em] ${TONES[tone]} ${className}`}
  >
    {children}
  </span>
);
