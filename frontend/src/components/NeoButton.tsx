import React from 'react';

export type ButtonVariant = 'filled' | 'tonal' | 'outlined' | 'text' | 'danger';
export type ButtonSize = 'sm' | 'md' | 'lg';

interface NeoButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  isLoading?: boolean;
  icon?: React.ReactNode;
}

const SIZES: Record<ButtonSize, string> = {
  sm: 'h-8 px-3 text-[12px] gap-1.5 rounded-[7px]',
  md: 'h-9 px-3.5 text-[13px] gap-2 rounded-[8px]',
  lg: 'h-10 px-4 text-[13px] gap-2 rounded-[8px]',
};

const VARIANTS: Record<ButtonVariant, string> = {
  filled:
    'bg-[var(--color-primary)] text-[var(--color-on-primary)] hover:opacity-90 active:opacity-80',
  tonal:
    'border border-[var(--color-primary-border)] bg-[var(--color-primary-container)] text-[var(--color-on-primary-container)] hover:opacity-90 active:opacity-80',
  outlined:
    'border border-[var(--color-border-strong)] bg-[var(--color-surface)] text-[var(--color-on-surface)] hover:bg-[var(--color-surface-elevated)] active:bg-[var(--color-surface-hover)]',
  text: 'bg-transparent text-[var(--color-on-surface-variant)] hover:bg-[var(--color-surface-elevated)] hover:text-[var(--color-on-surface)]',
  danger: 'bg-[var(--color-danger-fill)] text-white hover:opacity-90 active:opacity-80',
};

export const NeoButton: React.FC<NeoButtonProps> = ({
  children,
  variant = 'filled',
  size = 'md',
  isLoading = false,
  icon,
  disabled,
  className = '',
  ...props
}) => {
  return (
    <button
      type="button"
      disabled={disabled || isLoading}
      className={`inline-flex shrink-0 select-none items-center justify-center font-medium transition-[opacity,background-color,border-color,color] duration-150 disabled:cursor-not-allowed disabled:border-[var(--color-border)] disabled:bg-[var(--color-surface-elevated)] disabled:text-[var(--color-on-surface-variant)] disabled:opacity-60 ${SIZES[size]} ${VARIANTS[variant]} ${className}`}
      {...props}
    >
      {isLoading ? (
        <span
          aria-hidden="true"
          className="h-3.5 w-3.5 animate-spin rounded-full border-2 border-current border-t-transparent"
        />
      ) : (
        icon
      )}
      <span>{isLoading ? 'Working' : children}</span>
    </button>
  );
};
