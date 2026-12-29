import React, { useEffect, useState } from 'react';
import { AlertTriangle, RefreshCw } from 'lucide-react';
import { BrandLogo } from './BrandLogo';

interface SplashScreenProps {
  version?: string;
  isReady: boolean;
  error?: string | null;
  onRetry?: () => void;
  onDismiss: () => void;
}

const STAGES = [
  'Opening the local database',
  'Loading the filter index',
  'Binding the loopback listener',
  'Applying SafeSearch rewrites',
  'Warming the DoH client',
];

export const SplashScreen: React.FC<SplashScreenProps> = ({
  version = '0.6.0',
  isReady,
  error,
  onRetry,
  onDismiss,
}) => {
  const [stage, setStage] = useState(0);
  const [fading, setFading] = useState(false);

  useEffect(() => {
    if (isReady || error) return;
    const timer = setInterval(() => setStage((current) => (current + 1) % STAGES.length), 420);
    return () => clearInterval(timer);
  }, [isReady, error]);

  useEffect(() => {
    if (!isReady || error) return;
    const fade = setTimeout(() => setFading(true), 280);
    const dismiss = setTimeout(onDismiss, 540);
    return () => {
      clearTimeout(fade);
      clearTimeout(dismiss);
    };
  }, [isReady, error, onDismiss]);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Starting BlockAds Desktop"
      className={`fixed inset-0 z-50 flex items-center justify-center bg-[var(--color-bg)] transition-opacity duration-200 ${
        fading ? 'opacity-0' : 'opacity-100'
      }`}
    >
      <div className="panel-elevated w-[380px] p-6">
        <div className="flex items-center gap-3">
          <BrandLogo className="h-11 w-11 shrink-0" />
          <div>
            <p className="text-[18px] font-semibold leading-6 tracking-[-0.015em] text-[var(--color-on-surface)]">
              BlockAds Desktop
            </p>
            <p className="mono-data text-[12px] leading-4 text-[var(--color-on-surface-variant)]">
              v{version}
            </p>
          </div>
        </div>

        <div className="mt-5 h-1.5 w-full overflow-hidden rounded-[3px] bg-[var(--color-surface-elevated)]">
          <div
            className="h-full transition-[width] duration-300"
            style={{
              width: error ? '100%' : isReady ? '100%' : `${20 + stage * 16}%`,
              backgroundColor: error ? 'var(--color-danger)' : 'var(--color-primary)',
            }}
          />
        </div>

        <p
          className="mt-3 text-[12px] leading-4"
          role="status"
          style={{
            color: error
              ? 'var(--color-on-error-container)'
              : isReady
                ? 'var(--color-on-primary-container)'
                : 'var(--color-on-surface-variant)',
          }}
        >
          {error ? 'Engine start failed' : isReady ? 'Ready' : `${STAGES[stage]}...`}
        </p>

        {error ? (
          <div className="mt-4 flex flex-col gap-3">
            <p className="flex items-start gap-2 rounded-lg border border-[var(--color-error-border)] bg-[var(--color-error-container)] p-3 text-[12px] leading-5 text-[var(--color-on-error-container)]">
              <AlertTriangle
                aria-hidden="true"
                className="mt-0.5 h-4 w-4 shrink-0 text-[var(--color-danger)]"
              />
              {error}
            </p>
            {onRetry ? (
              <button
                type="button"
                onClick={onRetry}
                className="inline-flex h-9 items-center justify-center gap-2 rounded-[8px] bg-[var(--color-primary)] px-4 text-[13px] font-semibold text-[var(--color-on-primary)] hover:opacity-90"
              >
                <RefreshCw aria-hidden="true" className="h-4 w-4" />
                Retry
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
};
