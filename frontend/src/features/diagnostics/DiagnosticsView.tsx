import { useEffect, useState } from 'react';
import { RefreshCw } from 'lucide-react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ActivityChart, BlockRateGauge, RatioBar } from '../../components/ActivityChart';
import { ipc, errorMessage } from '../../lib/ipc';
import type { AppInfo, DiagnosticCheck, HistoryBucket, TelemetryStats } from '../../lib/types';

interface DiagnosticsViewProps {
  appInfo: AppInfo | null;
  telemetry: TelemetryStats | null;
  checks: DiagnosticCheck[];
  onRefresh: () => void;
  refreshing: boolean;
}

const RANGES = [
  { hours: 6, label: '6h', axis: '6h ago', title: 'last 6 hours', unit: '/h' },
  { hours: 24, label: '24h', axis: '24h ago', title: 'last 24 hours', unit: '/h' },
  { hours: 168, label: '7d', axis: '7d ago', title: 'last 7 days', unit: '/h' },
  { hours: 720, label: '30d', axis: '30d ago', title: 'last 30 days', unit: '/d' },
] as const;

function toneFor(status: string) {
  if (status === 'PASS') return <NeoBadge tone="active">Pass</NeoBadge>;
  if (status === 'FAIL') return <NeoBadge tone="blocked">Fail</NeoBadge>;
  if (status === 'WARN') return <NeoBadge tone="warn">Warn</NeoBadge>;
  return <NeoBadge tone="neutral">Info</NeoBadge>;
}

export function DiagnosticsView({
  appInfo,
  telemetry,
  checks,
  onRefresh,
  refreshing,
}: DiagnosticsViewProps) {
  const [hours, setHours] = useState<number>(24);
  const [buckets, setBuckets] = useState<HistoryBucket[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    ipc
      .getHistory(hours)
      .then((data) => {
        if (cancelled) return;
        setBuckets(data);
        setError(null);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(errorMessage(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [hours]);

  const activeRange = RANGES.find((r) => r.hours === hours) ?? RANGES[1];
  const blockRate = telemetry?.blockedPercent ?? 0;
  const totalAnswers = telemetry?.totalAnswers ?? 0;
  const totalBlocked = telemetry?.totalBlocked ?? 0;
  const totalAllowed = Math.max(0, totalAnswers - totalBlocked);

  return (
    <div className="flex flex-col gap-4">
      {/* Top asymmetric row: Block rate arc meter + question-titled time-series chart */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[0.8fr_1.5fr]">
        <NeoCard
          title="Filter effectiveness"
          subtitle="Cumulative ratio since engine start"
        >
          <div className="flex flex-col items-center gap-5 sm:flex-row sm:items-center">
            <BlockRateGauge percent={blockRate} />
            <div className="flex w-full min-w-0 flex-1 flex-col gap-3">
              <RatioBar blocked={totalBlocked} total={totalAnswers} height={7} />
              <dl className="divide-y divide-[var(--color-border)] text-[12.5px]">
                <div className="flex items-center justify-between py-2">
                  <dt className="text-[var(--color-on-surface-variant)]">Total answered</dt>
                  <dd className="mono-data font-semibold text-[var(--color-on-surface)]">
                    {totalAnswers.toLocaleString('en-US')}
                  </dd>
                </div>
                <div className="flex items-center justify-between py-2">
                  <dt className="text-[var(--color-on-surface-variant)]">Blocked</dt>
                  <dd className="mono-data font-semibold text-[var(--color-danger)]">
                    {totalBlocked.toLocaleString('en-US')}
                  </dd>
                </div>
                <div className="flex items-center justify-between py-2">
                  <dt className="text-[var(--color-on-surface-variant)]">Allowed</dt>
                  <dd className="mono-data font-semibold text-[var(--color-info)]">
                    {totalAllowed.toLocaleString('en-US')}
                  </dd>
                </div>
              </dl>
            </div>
          </div>
        </NeoCard>

        <NeoCard
          title={`Blocked vs allowed queries, ${activeRange.title}`}
          subtitle={hours > 168 ? 'Daily SQLite buckets' : 'Hourly SQLite buckets'}
          headerAction={
            <div className="inline-flex rounded-[7px] border border-[var(--color-border)] bg-[var(--color-bg)] p-0.5">
              {RANGES.map((range) => {
                const active = hours === range.hours;
                return (
                  <button
                    key={range.hours}
                    type="button"
                    aria-pressed={active}
                    onClick={() => setHours(range.hours)}
                    className={`rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors ${
                      active
                        ? 'bg-[var(--color-info-container)] text-[var(--color-on-info-container)]'
                        : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                    }`}
                  >
                    {range.label}
                  </button>
                );
              })}
            </div>
          }
        >
          <ActivityChart
            buckets={buckets}
            loading={loading}
            error={error}
            rangeLabel={activeRange.axis}
            unitLabel={activeRange.unit}
          />
        </NeoCard>
      </div>

      {/* Bottom 2-column hairline ledgers */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.35fr_0.9fr]">
        <NeoCard
          title="Read-only diagnostics"
          subtitle="Checks never modify Windows network configuration"
          noPadding
          headerAction={
            <NeoButton
              size="sm"
              variant="outlined"
              icon={<RefreshCw aria-hidden="true" className="h-3.5 w-3.5" />}
              onClick={onRefresh}
              disabled={refreshing}
            >
              {refreshing ? 'Running' : 'Run checks'}
            </NeoButton>
          }
        >
          {checks.length === 0 ? (
            <p className="px-5 py-12 text-center text-[13px] text-[var(--color-on-surface-variant)]">
              {refreshing ? 'Running engine checks...' : 'Run checks to inspect the current state.'}
            </p>
          ) : (
            <ul className="divide-y divide-[var(--color-border)]">
              {checks.map((check) => (
                <li
                  key={`${check.category}-${check.name}`}
                  className="px-5 py-3.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    {toneFor(check.status)}
                    <span className="text-[13px] font-semibold text-[var(--color-on-surface)]">
                      {check.name}
                    </span>
                    <span className="text-[11px] text-[var(--color-on-surface-variant)]">
                      {check.category}
                    </span>
                  </div>
                  <p className="mt-1 text-[12px] leading-5 text-[var(--color-on-surface-variant)]">
                    {check.details}
                  </p>
                </li>
              ))}
            </ul>
          )}
        </NeoCard>

        {appInfo ? (
          <NeoCard
            title="Runtime specification"
            subtitle="Measured metadata from the Rust engine"
            noPadding
          >
            <dl className="divide-y divide-[var(--color-border)] text-[12.5px]">
              <SpecRow label="Version" value={appInfo.version} mono />
              <SpecRow label="Engine" value={appInfo.engine} />
              <SpecRow label="Platform" value={appInfo.platform} mono />
              <SpecRow label="Elevated" value={appInfo.elevated ? 'Yes' : 'No'} />
              <SpecRow label="Profile" value={appInfo.portable ? 'Portable' : 'Installed'} />
              <SpecRow
                label="Working set"
                value={telemetry ? `${telemetry.memoryMb.toFixed(1)} MB` : '--'}
                mono
              />
              <SpecRow
                label="Cache utilization"
                value={
                  telemetry
                    ? `${telemetry.cachedEntries} / ${telemetry.cacheCapacity} (${telemetry.cacheHitRate.toFixed(0)}%)`
                    : '--'
                }
                mono
              />
              <div className="px-5 py-3">
                <dt className="text-[11.5px] text-[var(--color-on-surface-variant)]">
                  Data directory
                </dt>
                <dd className="mono-data mt-1 break-all text-[11.5px] text-[var(--color-on-surface)]">
                  {appInfo.dataDir}
                </dd>
              </div>
            </dl>
          </NeoCard>
        ) : null}
      </div>
    </div>
  );
}

function SpecRow({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="flex items-center justify-between gap-3 px-5 py-2.5">
      <dt className="text-[var(--color-on-surface-variant)]">{label}</dt>
      <dd
        className={`text-right font-medium text-[var(--color-on-surface)] ${
          mono ? 'mono-data text-[12px]' : ''
        }`}
      >
        {value}
      </dd>
    </div>
  );
}
