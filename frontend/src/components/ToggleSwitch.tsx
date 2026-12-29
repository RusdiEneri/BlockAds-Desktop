import React from 'react';

interface ToggleSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  label: string;
}

export const ToggleSwitch: React.FC<ToggleSwitchProps> = ({
  checked,
  onChange,
  disabled = false,
  label,
}) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-label={label}
    disabled={disabled}
    onClick={() => onChange(!checked)}
    className={`relative inline-flex h-[26px] w-[46px] shrink-0 items-center rounded-full border transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--color-primary)] disabled:opacity-45 ${
      checked
        ? 'border-[var(--color-primary-fill)] bg-[var(--color-primary-fill)]'
        : 'border-[var(--color-outline)] bg-[var(--color-surface-elevated)]'
    }`}
  >
    <span
      aria-hidden="true"
      className={`pointer-events-none block rounded-full transition-transform duration-150 ${
        checked
          ? 'h-[18px] w-[18px] translate-x-[23px] bg-[var(--color-on-primary)]'
          : 'h-[16px] w-[16px] translate-x-[4px] bg-[var(--color-switch-off-thumb)]'
      }`}
    />
  </button>
);
