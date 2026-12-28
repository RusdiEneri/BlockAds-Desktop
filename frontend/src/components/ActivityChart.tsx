import { useMemo } from 'react';
import type { HistoryBucket } from '../lib/types';

interface ActivityChartProps {
  buckets: HistoryBucket[];
  loading: boolean;
  error: string | null;
}

/*
  Port of HomeActivityChart from blockads-android: two stacked bars per bucket
  (total queries behind, blocked in front), no axes labels except the last
  hour, height scaled to the busiest bucket. Data comes from the SQLite log, so
  an empty database renders an honest zero row instead of fake traffic.
*/
export function ActivityChart({ buckets, loading, error }: ActivityChartProps) {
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
      <p role="alert" className="rounded-xl bg-[#3f1518] px-3 py-2 text-[12px] text-[#fca5a5]">
        {error}
      </p>
    );
  }

  if (loading && buckets.length === 0) {
    return <p className="py-8 text-center text-[13px] text-[#8b949e]">Reading hourly buckets.</p>;
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-baseline justify-between">
        <p className="text-[12px] text-[#8b949e]">
          {totals.total === 0 ? 'No queries in this window' : `${totals.total.toLocaleString('en-US')} queries`}
        </p>
        <p className="text-[12px] text-[#fca5a5]">{totals.blocked.toLocaleString('en-US')} blocked</p>
      </div>

      <div className="flex h-[92px] items-end gap-[3px]" role="img" aria-label="Queries per hour for the last 24 hours">
        {buckets.map((bucket) => {
          const totalHeight = peak > 0 ? Math.max(2, (bucket.total / peak) * 92) : 2;
          const blockedHeight = bucket.total > 0 ? (bucket.blocked / bucket.total) * totalHeight : 0;
          const hour = bucket.bucket.slice(11, 13);
          return (
            <div
              key={bucket.bucket}
              className="relative flex-1"
              style={{ height: `${totalHeight}px` }}
              title={`${hour}:00 · ${bucket.total} queries, ${bucket.blocked} blocked`}
            >
              <span className="absolute inset-x-0 bottom-0 top-0 rounded-sm bg-[#1f6f36]" />
              {blockedHeight > 0 ? (
                <span
                  className="absolute inset-x-0 bottom-0 rounded-sm bg-[#ff6b6b]"
                  style={{ height: `${Math.min(blockedHeight, totalHeight)}px` }}
                />
              ) : null}
            </div>
          );
        })}
      </div>

      <div className="flex justify-between text-[11px] text-[#8b949e]">
        <span>24h ago</span>
        <span>Now</span>
      </div>
    </div>
  );
}
