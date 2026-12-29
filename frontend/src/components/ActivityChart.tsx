import { useMemo, useState } from 'react';
import type { HistoryBucket } from '../lib/types';

interface ActivityChartProps {
  buckets: HistoryBucket[];
  loading: boolean;
  error: string | null;
  rangeLabel?: string;
  unitLabel?: string;
}

export function ActivityChart({
  buckets,
  loading,
  error,
  rangeLabel = '24h ago',
  unitLabel = '/h',
}: ActivityChartProps) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  const peak = useMemo(
    () => buckets.reduce((max, bucket) => Math.max(max, bucket.total), 0),
    [buckets]
  );

  const totals = useMemo(
    () =>
      buckets.reduce(
        (acc, bucket) => ({
          total: acc.total + bucket.total,
          blocked: acc.blocked + bucket.blocked,
        }),
        { total: 0, blocked: 0 }
      ),
    [buckets]
  );

  if (error) {
    return (
      <p
        role="alert"
        className="rounded-lg border border-[var(--color-error-border)] bg-[var(--color-error-container)] px-3 py-2 text-[12px] text-[var(--color-on-error-container)]"
      >
        {error}
      </p>
    );
  }

  if (loading && buckets.length === 0) {
    return (
      <p className="py-12 text-center text-[13px] text-[var(--color-on-surface-variant)]">
        Reading SQLite query history.
      </p>
    );
  }

  const width = 640;
  const height = 160;
  const padTop = 10;
  const padBottom = 6;
  const chartH = height - padTop - padBottom;
  const step = buckets.length > 1 ? width / (buckets.length - 1) : width;
  const midPeak = Math.round(peak / 2);

  const coords = buckets.map((b, i) => {
    const x = buckets.length > 1 ? i * step : width / 2;
    const yTotal = peak > 0 ? padTop + chartH - (b.total / peak) * chartH : height - padBottom;
    const yBlocked = peak > 0 ? padTop + chartH - (b.blocked / peak) * chartH : height - padBottom;
    return { x, yTotal, yBlocked, bucket: b };
  });

  const totalPoints = coords.map((c) => `${c.x.toFixed(1)},${c.yTotal.toFixed(1)}`);
  const blockedPoints = coords.map((c) => `${c.x.toFixed(1)},${c.yBlocked.toFixed(1)}`);

  const areaPath =
    totalPoints.length > 1
      ? `M 0,${height - padBottom} L ${totalPoints.join(' L ')} L ${width},${height - padBottom} Z`
      : '';
  const blockedAreaPath =
    blockedPoints.length > 1
      ? `M 0,${height - padBottom} L ${blockedPoints.join(' L ')} L ${width},${height - padBottom} Z`
      : '';

  const hovered = hoverIdx !== null ? coords[hoverIdx] : null;
  const hoveredRate =
    hovered && hovered.bucket.total > 0
      ? ((hovered.bucket.blocked / hovered.bucket.total) * 100).toFixed(1)
      : '0.0';

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
        <div className="flex flex-wrap items-center gap-4">
          <span className="flex items-center gap-1.5 text-[var(--color-on-surface)]">
            <span aria-hidden="true" className="h-2.5 w-2.5 rounded-[3px] bg-[var(--color-info)]" />
            <span className="num font-medium">{totals.total.toLocaleString('en-US')}</span>
            <span className="text-[var(--color-on-surface-variant)]">total</span>
          </span>
          <span className="flex items-center gap-1.5 text-[var(--color-on-surface)]">
            <span aria-hidden="true" className="h-2.5 w-2.5 rounded-[3px] bg-[var(--color-danger)]" />
            <span className="num font-medium">{totals.blocked.toLocaleString('en-US')}</span>
            <span className="text-[var(--color-on-surface-variant)]">blocked</span>
          </span>
        </div>

        <span className="mono-data text-[11px] text-[var(--color-on-surface-variant)]">
          {hovered
            ? `${formatBucket(hovered.bucket.bucket)} | ${hovered.bucket.total} total | ${hovered.bucket.blocked} blocked (${hoveredRate}%)`
            : peak > 0
              ? `Hover chart to inspect bucket`
              : 'No queries in this window'}
        </span>
      </div>

      <div className="grid grid-cols-[auto_1fr] gap-2.5">
        <div
          aria-hidden="true"
          className="mono-data flex h-[160px] flex-col justify-between py-1 text-right text-[11px] leading-none text-[var(--color-on-surface-variant)]"
        >
          <span>{peak > 0 ? peak.toLocaleString('en-US') : '0'}</span>
          <span>{peak > 1 ? midPeak.toLocaleString('en-US') : ''}</span>
          <span>0</span>
        </div>

        <div className="relative min-w-0">
          <svg
            viewBox={`0 0 ${width} ${height}`}
            className="h-[160px] w-full overflow-visible"
            preserveAspectRatio="none"
            role="img"
            aria-label={`Query activity from ${rangeLabel} to now`}
            onMouseLeave={() => setHoverIdx(null)}
            onMouseMove={(event) => {
              if (coords.length === 0) return;
              const rect = event.currentTarget.getBoundingClientRect();
              const ratio = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
              const idx = Math.round(ratio * (coords.length - 1));
              setHoverIdx(idx);
            }}
          >
            <defs>
              <linearGradient id="queriesFill" x1="0" x2="0" y1="0" y2="1">
                <stop offset="0%" style={{ stopColor: 'var(--color-info)' }} stopOpacity="0.28" />
                <stop offset="100%" style={{ stopColor: 'var(--color-info)' }} stopOpacity="0.02" />
              </linearGradient>
              <linearGradient id="blockedFill" x1="0" x2="0" y1="0" y2="1">
                <stop offset="0%" style={{ stopColor: 'var(--color-danger)' }} stopOpacity="0.34" />
                <stop offset="100%" style={{ stopColor: 'var(--color-danger)' }} stopOpacity="0.04" />
              </linearGradient>
            </defs>

            <line
              x1="0"
              y1={padTop}
              x2={width}
              y2={padTop}
              strokeDasharray="3 4"
              style={{ stroke: 'var(--color-border)' }}
              strokeWidth="1"
            />
            <line
              x1="0"
              y1={padTop + chartH / 2}
              x2={width}
              y2={padTop + chartH / 2}
              strokeDasharray="3 4"
              style={{ stroke: 'var(--color-border)' }}
              strokeWidth="1"
            />
            <line
              x1="0"
              y1={height - padBottom}
              x2={width}
              y2={height - padBottom}
              style={{ stroke: 'var(--color-border-strong)' }}
              strokeWidth="1"
            />

            {areaPath ? <path d={areaPath} fill="url(#queriesFill)" /> : null}
            {totalPoints.length > 1 ? (
              <polyline
                fill="none"
                style={{ stroke: 'var(--color-info)' }}
                strokeWidth="2"
                strokeLinejoin="round"
                points={totalPoints.join(' ')}
              />
            ) : null}

            {totals.blocked > 0 && blockedAreaPath ? (
              <>
                <path d={blockedAreaPath} fill="url(#blockedFill)" />
                <polyline
                  fill="none"
                  style={{ stroke: 'var(--color-danger)' }}
                  strokeWidth="2"
                  strokeLinejoin="round"
                  points={blockedPoints.join(' ')}
                />
              </>
            ) : null}

            {hovered ? (
              <line
                x1={hovered.x}
                y1={padTop}
                x2={hovered.x}
                y2={height - padBottom}
                style={{ stroke: 'var(--color-outline)' }}
                strokeWidth="1"
              />
            ) : null}
          </svg>

          <div className="mono-data mt-2 flex justify-between text-[11px] text-[var(--color-on-surface-variant)]">
            <span>{rangeLabel}</span>
            <span>
              {peak > 0 ? `Peak ${peak.toLocaleString('en-US')}${unitLabel}` : 'Idle'}
            </span>
            <span>Now</span>
          </div>
        </div>
      </div>
    </div>
  );
}

interface MiniBarChartProps {
  values: number[];
  color: string;
}

export function MiniBarChart({ values, color }: MiniBarChartProps) {
  const slice = values.slice(-12);
  const bars = slice.length > 0 ? slice : new Array<number>(12).fill(0);
  const max = Math.max(...bars, 0);

  return (
    <div className="flex h-7 items-end gap-[2px]" aria-hidden="true">
      {bars.map((value, idx) => {
        const pct = max > 0 ? Math.max(12, Math.round((value / max) * 100)) : 12;
        return (
          <span
            key={idx}
            className="w-1 rounded-t-[2px]"
            style={{
              height: `${pct}%`,
              backgroundColor: max > 0 ? color : 'var(--color-border-strong)',
              opacity: max > 0 ? 0.5 + (idx / bars.length) * 0.5 : 0.7,
            }}
          />
        );
      })}
    </div>
  );
}

/* Reusable segmented proportion bar motif used on Home and Diagnostics. */
export function RatioBar({
  blocked,
  total,
  height = 6,
}: {
  blocked: number;
  total: number;
  height?: number;
}) {
  const pct = total > 0 ? Math.max(0, Math.min(100, (blocked / total) * 100)) : 0;
  return (
    <div
      className="flex w-full overflow-hidden rounded-[3px] bg-[var(--color-surface-elevated)]"
      style={{ height }}
      role="img"
      aria-label={total > 0 ? `${pct.toFixed(1)}% blocked` : 'No queries recorded'}
    >
      {total > 0 ? (
        <>
          <span
            className="h-full transition-[width] duration-200"
            style={{ width: `${pct}%`, backgroundColor: 'var(--color-danger)' }}
          />
          <span
            className="h-full transition-[width] duration-200"
            style={{ width: `${100 - pct}%`, backgroundColor: 'var(--color-info)' }}
          />
        </>
      ) : null}
    </div>
  );
}

/* Crisp SVG arc gauge used on Diagnostics summary. */
export function BlockRateGauge({ percent }: { percent: number }) {
  const clamped = Math.max(0, Math.min(100, percent));
  const r = 54;
  const circumference = 2 * Math.PI * r;
  const offset = circumference - (clamped / 100) * circumference;

  return (
    <div className="relative flex h-[136px] w-[136px] shrink-0 items-center justify-center">
      <svg viewBox="0 0 136 136" className="h-full w-full -rotate-90" aria-hidden="true">
        <circle
          cx="68"
          cy="68"
          r={r}
          fill="none"
          style={{ stroke: 'var(--color-surface-elevated)' }}
          strokeWidth="10"
        />
        <circle
          cx="68"
          cy="68"
          r={r}
          fill="none"
          style={{ stroke: 'var(--color-primary)' }}
          strokeWidth="10"
          strokeLinecap="butt"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
        />
      </svg>
      <div className="absolute inset-0 flex flex-col items-center justify-center text-center">
        <span className="num text-[26px] font-bold leading-7 tracking-[-0.02em] text-[var(--color-on-surface)]">
          {clamped.toFixed(1)}%
        </span>
        <span className="mt-0.5 text-[11px] text-[var(--color-on-surface-variant)]">blocked</span>
      </div>
    </div>
  );
}

function formatBucket(raw: string): string {
  return raw.replace('T', ' ').replace('Z', '');
}
