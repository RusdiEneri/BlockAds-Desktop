import React from 'react';

/*
  Port of the Android PowerButton: 180dp circular button, radial glow that
  tracks state, breathing scale while active. Colours are the APK's own state
  palette (protected green, connecting blue, stopping orange, off red).
*/
type PowerState = 'active' | 'connecting' | 'stopping' | 'off';

const COLOR: Record<PowerState, string> = {
  active: '#39d353',
  connecting: '#58a6ff',
  stopping: '#ff9800',
  off: '#ff6b6b',
};

const INK: Record<PowerState, string> = {
  active: '#071a0e',
  connecting: '#071a0e',
  stopping: '#0d1117',
  off: '#0d1117',
};

interface PowerButtonProps {
  state: PowerState;
  onClick: () => void;
  disabled?: boolean;
  label: string;
}

export const PowerButton: React.FC<PowerButtonProps> = ({ state, onClick, disabled, label }) => {
  const color = COLOR[state];
  const ink = INK[state];
  const active = state === 'active';
  const busy = state === 'connecting' || state === 'stopping';

  return (
    <div className="relative flex h-[180px] w-[180px] items-center justify-center">
      <span
        aria-hidden="true"
        className={`absolute inset-0 rounded-full ${active && !busy ? 'pulse-soft' : ''}`}
        style={{
          background: `radial-gradient(circle, ${color}${active ? '66' : busy ? '4d' : '33'} 0%, transparent 68%)`,
        }}
      />
      <button
        type="button"
        onClick={onClick}
        disabled={disabled || busy}
        aria-label={label}
        aria-pressed={active}
        className="relative flex h-[136px] w-[136px] items-center justify-center rounded-full transition-transform duration-300 focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-[#f0f6fc] active:scale-[0.97] disabled:cursor-progress"
        style={{
          backgroundColor: color,
          color: ink,
          boxShadow: `0 10px 30px ${color}40`,
        }}
      >
        {busy ? (
          <span
            aria-hidden="true"
            className="h-9 w-9 animate-spin rounded-full border-[3px] border-current border-t-transparent"
          />
        ) : (
          <svg viewBox="0 0 24 24" className="h-10 w-10" fill="none" stroke="currentColor" strokeWidth="2.2" aria-hidden="true">
            <path d="M12 3v9" strokeLinecap="round" />
            <path d="M18.4 6.6a9 9 0 1 1-12.8 0" strokeLinecap="round" />
          </svg>
        )}
      </button>
    </div>
  );
};
