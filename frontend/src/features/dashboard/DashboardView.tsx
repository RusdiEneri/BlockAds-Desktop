import { useEffect, useState } from 'react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { PowerButton } from '../../components/PowerButton';
import { ActivityChart } from '../../components/ActivityChart';
import { ipc, errorMessage } from '../../lib/ipc';
import type { HistoryBucket, LiveEvent, ProtectionStatus, TelemetryStats } from '../../lib/types';

interface DashboardViewProps {
  status: ProtectionStatus | null;
  telemetry: TelemetryStats | null;
  feed: LiveEvent[];
  onToggle: (enabled: boolean) => void;
  busy: boolean;
  error: string | null;
}

export function DashboardView({ status, telemetry, feed, onToggle, busy, error }: DashboardViewProps) {
  const [domain, setDomain] = useState('');
  const [probe, setProbe] = useState<string | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [history, setHistory] = useState<HistoryBucket[]>([]);
  const [historyLoading, setHistoryLoading] = useState(true);
  const [historyError, setHistoryError] = useState<string | null>(null);

  const armed = status?.armed ?? false;
  const running = status?.running ?? false;
  const protectedNow = status?.systemDns ?? false;
  const state = !running ? 'off' : busy ? (armed ? 'stopping' : 'connecting') : protectedNow ? 'active' : 'off';

  useEffect(() => {
    if (!probeError) return;
    const timer = setTimeout(() => setProbeError(null), 6000);
    return () => clearTimeout(timer);
  }, [probeError]);

  useEffect(() => {
    let cancelled = false;
    const load = () => {
      ipc
        .getHistory(24)
        .then((buckets) => {
          if (cancelled) return;
          setHistory(buckets);
          setHistoryError(null);
        })
        .catch((err) => {
          if (cancelled) return;
          setHistoryError(errorMessage(err));
        })
        .finally(() => {
          if (!cancelled) setHistoryLoading(false);
        });
    };
    load();
    // Hourly buckets only change once a minute at most; polling keeps the
    // chart honest without hammering SQLite on every query event.
    const timer = setInterval(load, 30_000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);

  async function runProbe() {
    setProbe(null);
    setProbeError(null);
    try {
      const result = await ipc.simulateQuery(domain.trim(), 'A');
      setProbe(result.verdict);
    } catch (err) {
      setProbeError(err instanceof Error ? err.message : String(err));
    }
  }

  const headline = busy
    ? armed
      ? 'Disconnecting'
      : 'Connecting'
    : protectedNow
      ? 'Protected'
      : 'Unprotected';

  const headlineColor = busy ? '#ff9800' : protectedNow ? '#39d353' : '#ff6b6b';

  const ambient = busy ? 'ambient-busy' : protectedNow ? 'ambient-protected' : 'ambient-idle';

  const blocked = feed.filter((entry) => entry.status === 'BLOCKED').slice(0, 6);

  return (
    <div className="flex flex-col gap-4">
      {error ? (
        <div role="alert" className="rounded-xl bg-[#3f1518] px-4 py-3 text-[13px] text-[#fca5a5]">
          {error}
        </div>
      ) : null}

      <NeoCard noPadding className={`${ambient} px-6 pb-6 pt-6`}>
        <div className="flex flex-col items-center text-center">
          <h1 className="text-[28px] font-bold leading-9" style={{ color: headlineColor }}>
            {headline}
          </h1>
          <p className="mt-2 max-w-[420px] text-[14px] leading-5 text-[#8b949e]">{status?.message ?? 'Reading engine state.'}</p>

          <div className="mt-3 flex flex-wrap items-center justify-center gap-2">
            <NeoBadge tone={status?.systemDns ? 'active' : 'neutral'}>
              {status?.systemDns ? 'System DNS routed' : 'Loopback only'}
            </NeoBadge>
            <NeoBadge tone="neutral">{status?.listenAddr ?? 'no listener'}</NeoBadge>
          </div>

          <div className="mt-4 mb-2 flex h-[198px] items-center justify-center">
            <PowerButton
              state={state}
              onClick={() => onToggle(!armed)}
              disabled={busy}
              label={armed ? 'Disconnect protection' : 'Connect protection'}
            />
          </div>

          <p className="text-[12px] leading-4 text-[#8b949e]">
            {protectedNow ? 'Every app follows the filter index.' : 'Windows keeps its current DNS servers.'}
          </p>
        </div>
      </NeoCard>

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatCard label="Blocked" value={formatCount(telemetry?.totalBlocked ?? 0)} tone="#fca5a5" />
        <StatCard label="Queries" value={formatCount(telemetry?.totalAnswers ?? 0)} />
        <StatCard
          label="Cache hit"
          value={`${(telemetry?.cacheHitRate ?? 0).toFixed(0)}%`}
          hint={`${telemetry?.cachedEntries ?? 0} entries`}
        />
        <StatCard label="Uptime" value={formatUptime(telemetry?.uptimeSeconds ?? 0)} />
      </div>

      <NeoCard title="Activity, last 24 hours" subtitle="Hourly query volume from the local log, blocked shown in red">
        <ActivityChart buckets={history} loading={historyLoading} error={historyError} />
      </NeoCard>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_1fr]">
        <NeoCard
          title="Recent blocked"
          subtitle={blocked.length ? 'Latest hits from the live index' : undefined}
          headerAction={<NeoBadge tone={armed ? 'active' : 'neutral'}>{armed ? 'Live' : 'Paused'}</NeoBadge>}
        >
          {blocked.length === 0 ? (
            <p className="py-8 text-center text-[13px] text-[#8b949e]">
              {armed
                ? 'Nothing blocked yet. Open a page with ads and it will appear here.'
                : 'Protection is off, so no queries are being filtered.'}
            </p>
          ) : (
            <ul className="-mx-1">
              {blocked.map((entry, index) => (
                <li
                  key={`${entry.id}-${entry.domain}`}
                  className="flex items-center gap-3 rounded-lg px-1 py-2"
                >
                  <span className="w-5 text-[12px] font-bold text-[#6e7681]">{index + 1}</span>
                  <span className="min-w-0 flex-1 truncate text-[13px] text-[#f0f6fc]" title={entry.domain}>
                    {entry.domain}
                  </span>
                  <span className="text-[11px] text-[#8b949e]">{entry.queryType}</span>
                </li>
              ))}
            </ul>
          )}
        </NeoCard>

        <NeoCard title="Test a domain" subtitle="Ask the local index for its verdict">
          <form
            onSubmit={(event) => {
              event.preventDefault();
              void runProbe();
            }}
            className="flex flex-col gap-3"
          >
            <label htmlFor="probe" className="text-[12px] text-[#8b949e]">
              Domain
            </label>
            <div className="flex gap-2">
              <input
                id="probe"
                value={domain}
                onChange={(event) => setDomain(event.target.value)}
                placeholder="doubleclick.net"
                className="min-w-0 flex-1 rounded-xl border border-[#30363d] bg-[#0d1117] px-3 py-2 text-[13px] text-[#f0f6fc] outline-none placeholder:text-[#6e7681] focus:border-[#39d353]"
              />
              <NeoButton type="submit" variant="tonal" disabled={!domain.trim()}>
                Check
              </NeoButton>
            </div>
            {probe ? (
              <p className="rounded-xl bg-[#163822] px-3 py-2 text-[12px] text-[#86efac]">{probe}</p>
            ) : null}
            {probeError ? (
              <p className="rounded-xl bg-[#3f1518] px-3 py-2 text-[12px] text-[#fca5a5]">{probeError}</p>
            ) : null}
          </form>
        </NeoCard>
      </div>
    </div>
  );
}

function StatCard({ label, value, hint, tone }: { label: string; value: string; hint?: string; tone?: string }) {
  return (
    <NeoCard noPadding className="px-4 py-3">
      <p className="text-[11px] font-semibold uppercase tracking-[0.06em] text-[#8b949e]">{label}</p>
      <p className="mt-1 text-[22px] font-bold leading-7" style={{ color: tone ?? '#f0f6fc' }}>
        {value}
      </p>
      {hint ? <p className="text-[11px] text-[#6e7681]">{hint}</p> : null}
    </NeoCard>
  );
}

function formatCount(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}k`;
  return String(value);
}

function formatUptime(seconds: number): string {
  if (!seconds || seconds < 1) return '--';
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours > 0) return `${hours}h ${minutes}m`;
  return `${minutes}m`;
}
