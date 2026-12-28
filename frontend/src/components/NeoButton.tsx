import React from 'react';

export type ButtonVariant = 'filled' | 'tonal' | 'outlined' | 'text' | 'danger';
export type ButtonSize = 'sm' | 'md' | 'lg';

interface NeoButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  isLoading?: boolean;
  /** Optional leading icon. M3 uses 18dp icons inside buttons. */
  icon?: React.ReactNode;
}

/*
  Material 3 button: full corner radius, 40dp height at md, label weight 500.
  The Android app uses filled buttons for primary actions and outlined/text for
  secondary ones, so those are the four variants offered here.
*/
const SIZES: Record<ButtonSize, string> = {
  sm: 'h-8 px-3 text-[12px] gap-1.5',
  md: 'h-10 px-4 text-[13px] gap-2',
  lg: 'h-12 px-5 text-[14px] gap-2',
};

const VARIANTS: Record<ButtonVariant, string> = {
  filled: 'bg-[#39d353] text-[#071a0e] hover:bg-[#4ade6b] active:bg-[#238636]',
  tonal: 'bg-[#163822] text-[#86efac] hover:bg-[#1c4729] active:bg-[#12301c]',
  outlined: 'bg-transparent text-[#86efac] border border-[#3d4a55] hover:bg-[#1b222b] active:bg-[#21262d]',
  text: 'bg-transparent text-[#39d353] hover:bg-[#1b222b] active:bg-[#21262d]',
  danger: 'bg-[#da3633] text-white hover:bg-[#e34949] active:bg-[#b62c2a]',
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
      className={`inline-flex select-none items-center justify-center rounded-full font-medium tracking-[0.01em] transition-colors duration-150 disabled:cursor-not-allowed disabled:bg-[#21262d] disabled:text-[#8b949e] disabled:opacity-60 ${SIZES[size]} ${VARIANTS[variant]} ${className}`}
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
