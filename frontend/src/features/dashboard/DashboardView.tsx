import { useEffect, useState } from 'react';
import { ChevronRight } from 'lucide-react';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { PowerButton, type PowerState } from '../../components/PowerButton';
import { MiniBarChart, RatioBar } from '../../components/ActivityChart';
import type { NavTab } from '../../components/Sidebar';
import { ipc, errorMessage } from '../../lib/ipc';
import type { Dict } from '../../lib/i18n';
import type { HistoryBucket, LiveEvent, ProtectionStatus, TelemetryStats } from '../../lib/types';

interface DashboardViewProps {
  status: ProtectionStatus | null;
  telemetry: TelemetryStats | null;
  feed: LiveEvent[];
  activeRuleCount: number;
  onToggle: (enabled: boolean) => void;
  onNavigate: (tab: NavTab) => void;
  onOpenLogs: (status: string) => void;
  onRulesChanged: () => void;
  busy: boolean;
  error: string | null;
  dict: Dict;
}

export function DashboardView({
  status,
  telemetry,
  feed,
  activeRuleCount,
  onToggle,
  onNavigate,
  onOpenLogs,
  onRulesChanged,
  busy,
  error,
  dict,
}: DashboardViewProps) {
  const [domain, setDomain] = useState('');
  const [probe, setProbe] = useState<string | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [streamMode, setStreamMode] = useState<'BLOCKED' | 'ALL'>('BLOCKED');
  const [ruleNotice, setRuleNotice] = useState<string | null>(null);
  const [ruleError, setRuleError] = useState<string | null>(null);
  const [history, setHistory] = useState<HistoryBucket[]>([]);

  const armed = status?.armed ?? false;
  const running = status?.running ?? false;
  const protectedNow = status?.systemDns ?? false;
  const loopbackOnly = running && armed && !protectedNow;

  const powerState: PowerState = !running
    ? 'off'
    : busy
      ? armed
        ? 'stopping'
        : 'connecting'
      : protectedNow
        ? 'active'
        : loopbackOnly
          ? 'loopback'
          : 'off';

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
          if (!cancelled) setHistory(buckets);
        })
        .catch(() => undefined);
    };
    load();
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
      setProbeError(errorMessage(err));
    }
  }

  async function quickRule(targetDomain: string, action: 'BLOCK' | 'ALLOW') {
    setRuleNotice(null);
    setRuleError(null);
    try {
      await ipc.upsertCustomRule(targetDomain, action, 'From home feed');
      setRuleNotice(`${targetDomain} set to ${action.toLowerCase()}.`);
      onRulesChanged();
    } catch (err) {
      setRuleError(errorMessage(err));
    }
  }

  const headline = busy
    ? armed
      ? 'Disconnecting'
      : 'Connecting'
    : protectedNow
      ? dict.badgeProtected
      : loopbackOnly
        ? dict.badgeLoopback
        : dict.badgeUnprotected;

  const headlineColor = busy
    ? 'var(--color-info)'
    : protectedNow
      ? 'var(--color-primary)'
      : loopbackOnly
        ? 'var(--color-warn)'
        : 'var(--color-danger)';

  const dialBackdrop = busy
    ? 'dial-backdrop-busy'
    : protectedNow
      ? 'dial-backdrop-protected'
      : loopbackOnly
        ? 'dial-backdrop-loopback'
        : 'dial-backdrop-idle';

  const totalSeries = history.map((b) => b.total);
  const blockedSeries = history.map((b) => b.blocked);
  const blockRate = telemetry?.blockedPercent ?? 0;
  const totalAnswers = telemetry?.totalAnswers ?? 0;
  const totalBlocked = telemetry?.totalBlocked ?? 0;
  const dohHost = extractHost(status?.upstreamUrl);
  const listenPort = status?.listenAddr?.split(':')[1] ?? 'off';
  const streamRows =
    streamMode === 'BLOCKED'
      ? feed.filter((entry) => entry.status === 'BLOCKED').slice(0, 8)
      : feed.slice(0, 8);

  return (
    <div className="flex flex-col gap-4">
      {error ? (
        <div
          role="alert"
          className="rounded-[10px] border border-[var(--color-error-border)] bg-[var(--color-error-container)] px-4 py-3 text-[13px] text-[var(--color-on-error-container)]"
        >
          {error}
        </div>
      ) : null}

      {/* Asymmetric desktop command layout: Instrument Stage + Live Stream */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_1fr]">
        <div className="flex flex-col gap-4">
          {/* Primary instrument panel with tick-ring dial and 4-stage live pipeline strip */}
          <section className="panel overflow-hidden">
            <div
              className={`flex flex-col items-center px-6 pt-6 pb-5 text-center sm:flex-row sm:items-center sm:justify-between sm:gap-6 sm:text-left ${dialBackdrop}`}
            >
              <div className="min-w-0 flex-1">
                <p className="text-[12px] font-medium text-[var(--color-on-surface-variant)]">
                  Protection state
                </p>
                <h2
                  className="mt-1 text-[34px] font-bold leading-[1.08] tracking-[-0.025em]"
                  style={{ color: headlineColor }}
                >
                  {headline}
                </h2>
                <p className="mt-2 max-w-[340px] text-[13px] leading-5 text-[var(--color-on-surface-variant)]">
                  {status?.message ?? 'Reading engine state.'}
                </p>

                <div className="mt-4 flex flex-wrap justify-center gap-2 sm:justify-start">
                  <NeoButton
                    variant={armed ? 'outlined' : 'filled'}
                    disabled={busy}
                    onClick={() => onToggle(!armed)}
                  >
                    {armed ? 'Pause protection' : 'Enable protection'}
                  </NeoButton>
                  <NeoButton variant="text" onClick={() => onNavigate('diagnostics')}>
                    Inspect stats
                  </NeoButton>
                </div>
              </div>

              <div className="mt-4 shrink-0 sm:mt-0">
                <PowerButton
                  state={powerState}
                  onClick={() => onToggle(!armed)}
                  disabled={busy}
                  blockRate={blockRate}
                  label={armed ? 'Disconnect protection' : 'Connect protection'}
                />
              </div>
            </div>

            {/* Live 4-stage DNS pipeline strip separated strictly by 1px hairlines */}
            <div className="grid grid-cols-2 divide-x divide-y divide-[var(--color-border)] border-t border-[var(--color-border)] sm:grid-cols-4 sm:divide-y-0">
              <PipelineStage
                label={status?.mode === 'wintun' ? 'Local VPN' : 'Listener'}
                value={
                  status?.mode === 'wintun'
                    ? running && status?.systemDns
                      ? '10.177.0.1:53'
                      : 'TUN idle'
                    : running
                      ? `127.0.0.1:${listenPort}`
                      : 'Off'
                }
                hint={
                  status?.mode === 'wintun' ? 'Wintun TUN' : running ? 'UDP / TCP' : 'Stopped'
                }
                onClick={() => onNavigate('settings')}
              />
              <PipelineStage
                label="Rules"
                value={formatCount(activeRuleCount)}
                hint="Active index"
                onClick={() => onNavigate('filters')}
              />
              <PipelineStage
                label="Cache"
                value={`${(telemetry?.cacheHitRate ?? 0).toFixed(0)}%`}
                hint={`${telemetry?.cachedEntries ?? 0} entries`}
                onClick={() => onNavigate('diagnostics')}
              />
              <PipelineStage
                label="DoH"
                value={dohHost || 'Unset'}
                hint={
                  telemetry?.upstreamLatencyMs
                    ? `${telemetry.upstreamLatencyMs} ms RTT`
                    : 'No RTT yet'
                }
                onClick={() => onNavigate('settings')}
              />
            </div>
          </section>

          {/* Single divided KPI ledger replacing repeated boxed stat cards */}
          <section className="panel overflow-hidden">
            <div className="grid grid-cols-1 divide-y divide-[var(--color-border)] sm:grid-cols-2 sm:divide-x sm:divide-y-0">
              <button
                type="button"
                onClick={() => onOpenLogs('ALL')}
                className="group flex items-end justify-between gap-4 px-5 py-4 text-left transition-colors hover:bg-[var(--color-surface-elevated)]"
              >
                <div>
                  <p className="text-[12px] text-[var(--color-on-surface-variant)]">
                    {dict.totalQueries}
                  </p>
                  <p className="num mt-1 text-[28px] font-bold leading-8 tracking-[-0.02em] text-[var(--color-on-surface)]">
                    {formatCount(totalAnswers)}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <MiniBarChart values={totalSeries} color="var(--color-info)" />
                  <ChevronRight
                    aria-hidden="true"
                    className="h-4 w-4 text-[var(--color-on-surface-variant)] transition-transform group-hover:translate-x-0.5"
                  />
                </div>
              </button>

              <button
                type="button"
                onClick={() => onOpenLogs('BLOCKED')}
                className="group flex items-end justify-between gap-4 px-5 py-4 text-left transition-colors hover:bg-[var(--color-surface-elevated)]"
              >
                <div>
                  <p className="text-[12px] text-[var(--color-on-surface-variant)]">
                    {dict.blocked}
                  </p>
                  <p className="num mt-1 text-[28px] font-bold leading-8 tracking-[-0.02em] text-[var(--color-danger)]">
                    {formatCount(totalBlocked)}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <MiniBarChart values={blockedSeries} color="var(--color-danger)" />
                  <ChevronRight
                    aria-hidden="true"
                    className="h-4 w-4 text-[var(--color-on-surface-variant)] transition-transform group-hover:translate-x-0.5"
                  />
                </div>
              </button>
            </div>

            <div className="border-t border-[var(--color-border)] px-5 py-4">
              <div className="mb-2 flex items-baseline justify-between gap-2">
                <span className="text-[12px] text-[var(--color-on-surface-variant)]">
                  {dict.blockRate}
                </span>
                <span className="num text-[14px] font-semibold text-[var(--color-on-surface)]">
                  {blockRate.toFixed(1)}%
                </span>
              </div>
              <RatioBar blocked={totalBlocked} total={totalAnswers} height={7} />
              <div className="mono-data mt-3 flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-[11px] text-[var(--color-on-surface-variant)]">
                <span>Uptime {formatUptime(telemetry?.uptimeSeconds ?? 0)}</span>
                <span>{telemetry ? `${telemetry.memoryMb.toFixed(1)} MB RAM` : 'RAM --'}</span>
                <span>Peak {(telemetry?.peakQueriesPerSec ?? 0).toFixed(1)} q/s</span>
              </div>
            </div>
          </section>
        </div>

        {/* Right column: Instant domain probe + hairline-divided live query stream */}
        <section className="panel flex min-h-[420px] flex-col overflow-hidden">
          <div className="border-b border-[var(--color-border)] px-5 py-3.5">
            <form
              onSubmit={(event) => {
                event.preventDefault();
                void runProbe();
              }}
              className="flex flex-col gap-2"
            >
              <label
                htmlFor="probe"
                className="text-[12px] font-medium text-[var(--color-on-surface-variant)]"
              >
                {dict.testDomain}
              </label>
              <div className="flex gap-2">
                <input
                  id="probe"
                  value={domain}
                  onChange={(event) => setDomain(event.target.value)}
                  placeholder="doubleclick.net"
                  className="mono-data h-9 min-w-0 flex-1 rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:font-sans placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]"
                />
                <NeoButton type="submit" variant="tonal" size="md" disabled={!domain.trim()}>
                  {dict.check}
                </NeoButton>
              </div>
              {probe ? (
                <p className="rounded-[7px] border border-[var(--color-ok-border)] bg-[var(--color-ok-container)] px-3 py-1.5 text-[12px] text-[var(--color-on-ok-container)]">
                  {probe}
                </p>
              ) : null}
              {probeError ? (
                <p
                  role="alert"
                  className="rounded-[7px] border border-[var(--color-error-border)] bg-[var(--color-error-container)] px-3 py-1.5 text-[12px] text-[var(--color-on-error-container)]"
                >
                  {probeError}
                </p>
              ) : null}
            </form>
          </div>

          <div className="flex items-center justify-between gap-2 border-b border-[var(--color-border)] px-5 py-2.5">
            <div className="flex items-center gap-1 rounded-[7px] border border-[var(--color-border)] bg-[var(--color-bg)] p-0.5">
              {(['BLOCKED', 'ALL'] as const).map((mode) => {
                const active = streamMode === mode;
                return (
                  <button
                    key={mode}
                    type="button"
                    aria-pressed={active}
                    onClick={() => setStreamMode(mode)}
                    className={`rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors ${
                      active
                        ? 'bg-[var(--color-surface-elevated)] text-[var(--color-on-surface)]'
                        : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                    }`}
                  >
                    {mode === 'BLOCKED' ? dict.recentBlocked : 'All live'}
                  </button>
                );
              })}
            </div>

            <button
              type="button"
              onClick={() => onOpenLogs(streamMode)}
              className="text-[12px] font-medium text-[var(--color-primary)] hover:underline"
            >
              {dict.viewAll}
            </button>
          </div>

          {ruleNotice ? (
            <p className="border-b border-[var(--color-border)] bg-[var(--color-ok-container)] px-5 py-2 text-[12px] text-[var(--color-on-ok-container)]">
              {ruleNotice}
            </p>
          ) : null}
          {ruleError ? (
            <p
              role="alert"
              className="border-b border-[var(--color-border)] bg-[var(--color-error-container)] px-5 py-2 text-[12px] text-[var(--color-on-error-container)]"
            >
              {ruleError}
            </p>
          ) : null}

          {streamRows.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center px-6 py-12 text-center">
              <p className="text-[13px] font-medium text-[var(--color-on-surface)]">
                {armed ? 'Waiting for matching queries' : 'Protection is paused'}
              </p>
              <p className="mt-1 max-w-[300px] text-[12px] leading-5 text-[var(--color-on-surface-variant)]">
                {armed
                  ? 'Requests hitting the loopback listener will stream here in real time.'
                  : 'Enable protection above to start filtering and streaming queries.'}
              </p>
            </div>
          ) : (
            <ul className="flex-1 divide-y divide-[var(--color-border)] overflow-y-auto">
              {streamRows.map((entry) => {
                const isBlocked = entry.status === 'BLOCKED';
                const isFailed = entry.status === 'FAILED';
                return (
                  <li
                    key={entry.id}
                    className="flex items-center justify-between gap-3 px-5 py-2.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                  >
                    <div className="min-w-0 flex-1">
                      <p
                        className="mono-data truncate text-[12.5px] font-medium text-[var(--color-on-surface)]"
                        title={entry.domain}
                      >
                        {entry.domain}
                      </p>
                      <p className="mono-data mt-0.5 truncate text-[11px] text-[var(--color-on-surface-variant)]">
                        {entry.time}
                        {entry.appName ? ` · ${entry.appName}` : ''} · {entry.queryType}
                        {entry.status === 'ALLOWED' ? ` · ${entry.latencyMs}ms` : ''}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <NeoBadge tone={isBlocked ? 'blocked' : isFailed ? 'warn' : 'active'}>
                        {isBlocked ? 'Blocked' : isFailed ? 'Failed' : 'Allowed'}
                      </NeoBadge>
                      <button
                        type="button"
                        onClick={() => void quickRule(entry.domain, isBlocked ? 'ALLOW' : 'BLOCK')}
                        className="rounded-[5px] border border-[var(--color-border-strong)] px-2 py-0.5 text-[11px] font-medium text-[var(--color-on-surface-variant)] transition-colors hover:border-[var(--color-outline)] hover:text-[var(--color-on-surface)]"
                      >
                        {isBlocked ? dict.allowAction : dict.blockAction}
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}

function PipelineStage({
  label,
  value,
  hint,
  onClick,
}: {
  label: string;
  value: string;
  hint: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex min-w-0 flex-col items-start px-4 py-3 text-left transition-colors hover:bg-[var(--color-surface-elevated)]"
    >
      <span className="text-[11px] text-[var(--color-on-surface-variant)]">{label}</span>
      <span className="mono-data mt-0.5 w-full truncate text-[13px] font-semibold text-[var(--color-on-surface)]">
        {value}
      </span>
      <span className="mono-data mt-0.5 truncate text-[11px] text-[var(--color-on-surface-variant)]">
        {hint}
      </span>
    </button>
  );
}

function extractHost(url?: string): string {
  if (!url) return '';
  try {
    return new URL(url).hostname;
  } catch {
    return '';
  }
}

function formatCount(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}K`;
  return String(value);
}

function formatUptime(seconds: number): string {
  if (!seconds || seconds < 1) return '--';
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours > 0) return `${hours}h ${minutes}m`;
  return `${minutes}m`;
}
