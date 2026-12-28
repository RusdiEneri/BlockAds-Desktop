import React, { useEffect, useState } from 'react';
import { AlertTriangle, RefreshCw, ShieldCheck } from 'lucide-react';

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

export const SplashScreen: React.FC<SplashScreenProps> = ({ version = '0.5.1', isReady, error, onRetry, onDismiss }) => {
  const [stage, setStage] = useState(0);
  const [fading, setFading] = useState(false);

  useEffect(() => {
    if (isReady || error) return;
    const timer = setInterval(() => setStage((current) => (current + 1) % STAGES.length), 420);
    return () => clearInterval(timer);
  }, [isReady, error]);

  useEffect(() => {
    if (!isReady || error) return;
    const fade = setTimeout(() => setFading(true), 380);
    const dismiss = setTimeout(onDismiss, 700);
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
      className={`fixed inset-0 z-50 flex items-center justify-center bg-[#0d1117] transition-opacity duration-300 ${
        fading ? 'opacity-0' : 'opacity-100'
      }`}
    >
      <div className="w-[380px] rounded-2xl bg-[#161b22] p-6 m3-elev-2">
        <div className="flex items-center gap-3">
          <span className="flex h-12 w-12 items-center justify-center rounded-full bg-[#163822]">
            <ShieldCheck aria-hidden="true" className={`h-6 w-6 ${error ? 'text-[#ff6b6b]' : 'text-[#39d353]'}`} />
          </span>
          <div>
            <p className="text-[20px] font-semibold leading-6">BlockAds</p>
            <p className="text-[12px] leading-4 text-[#8b949e]">Desktop {version}</p>
          </div>
        </div>

        <div className="mt-5 h-1 w-full overflow-hidden rounded-full bg-[#21262d]">
          <div
            className="h-full rounded-full transition-[width] duration-300"
            style={{
              width: error ? '100%' : isReady ? '100%' : `${20 + stage * 16}%`,
              backgroundColor: error ? '#ff6b6b' : '#39d353',
            }}
          />
        </div>

        <p
          className="mt-3 text-[12px] leading-4"
          role="status"
          style={{ color: error ? '#fca5a5' : isReady ? '#86efac' : '#8b949e' }}
        >
          {error ? 'Engine start failed' : isReady ? 'Ready' : `${STAGES[stage]}...`}
        </p>

        {error ? (
          <div className="mt-4 flex flex-col gap-3">
            <p className="flex items-start gap-2 rounded-xl bg-[#3f1518] p-3 text-[12px] leading-5 text-[#f0f6fc]">
              <AlertTriangle aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0 text-[#ff6b6b]" />
              {error}
            </p>
            {onRetry ? (
              <button
                type="button"
                onClick={onRetry}
                className="inline-flex h-10 items-center justify-center gap-2 rounded-full bg-[#39d353] px-4 text-[13px] font-medium text-[#071a0e] hover:bg-[#4ade6b] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#39d353]"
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
