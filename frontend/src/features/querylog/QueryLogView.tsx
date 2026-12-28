import { useEffect, useState } from 'react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ipc, errorMessage } from '../../lib/ipc';
import type { LiveEvent, QueryLogEntry } from '../../lib/types';

interface QueryLogViewProps {
  feed: LiveEvent[];
}

const STATUS_FILTERS = ['ALL', 'BLOCKED', 'ALLOWED', 'FAILED'] as const;

export function QueryLogView({ feed }: QueryLogViewProps) {
  const [domain, setDomain] = useState('');
  const [status, setStatus] = useState<string>('ALL');
  const [entries, setEntries] = useState<QueryLogEntry[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const latestEventId = feed[0]?.id ?? 0;

  useEffect(() => {
    let cancelled = false;
    const timer = setTimeout(() => {
      setLoading(true);
      ipc
        .getQueryLog(domain, status, 200, 0)
        .then((result) => {
          if (cancelled) return;
          setEntries(result.entries);
          setTotal(result.total);
          setError(null);
        })
        .catch((err) => {
          if (cancelled) return;
          setError(errorMessage(err));
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 350);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [domain, status, latestEventId]);

  async function clearLog() {
    try {
      await ipc.clearQueryLog();
      const fresh = await ipc.getQueryLog(domain, status, 200, 0);
      setEntries(fresh.entries);
      setTotal(fresh.total);
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  return (
    <div className="flex flex-col gap-4">
      <NeoCard
        title="Query log"
        subtitle={loading ? 'Reading history' : `${total} records stored on this machine`}
        headerAction={
          <NeoButton variant="outlined" size="sm" onClick={clearLog} disabled={entries.length === 0}>
            Clear
          </NeoButton>
        }
      >
        <div className="flex flex-col gap-3 sm:flex-row sm:items-end">
          <div className="flex-1">
            <label htmlFor="log-domain" className="mb-1 block text-[12px] text-[#8b949e]">
              Domain contains
            </label>
            <input
              id="log-domain"
              value={domain}
              onChange={(event) => setDomain(event.target.value)}
              placeholder="analytics"
              className="w-full rounded-xl border border-[#30363d] bg-[#0d1117] px-3 py-2 text-[13px] text-[#f0f6fc] outline-none placeholder:text-[#8b949e] focus:border-[#39d353]"
            />
          </div>
          <fieldset>
            <legend className="mb-1 text-[12px] text-[#8b949e]">Verdict</legend>
            <div className="flex gap-2">
              {STATUS_FILTERS.map((option) => (
                <button
                  key={option}
                  type="button"
                  onClick={() => setStatus(option)}
                  aria-pressed={status === option}
                  className={`h-9 rounded-full px-3 text-[12px] font-medium transition-colors ${
                    status === option
                      ? 'bg-[#163822] text-[#86efac]'
                      : 'text-[#8b949e] hover:bg-[#21262d] hover:text-[#f0f6fc]'
                  }`}
                >
                  {option}
                </button>
              ))}
            </div>
          </fieldset>
        </div>

        {error ? (
          <p role="alert" className="mt-3 rounded-xl bg-[#3f1518] px-3 py-2 text-[12px] text-[#fca5a5]">
            {error}
          </p>
        ) : null}

        <div className="mt-3 overflow-x-auto">
          {entries.length === 0 && !loading ? (
            <p className="py-10 text-center text-[13px] text-[#8b949e]">
              {domain || status !== 'ALL'
                ? 'No records match these filters. Clear them to see the full history.'
                : 'History is empty. Queries appear here once they reach the listener.'}
            </p>
          ) : (
            <table className="w-full border-collapse text-left text-[12px]">
              <thead className="text-[#8b949e]">
                <tr>
                  <th className="border-b border-[#21262d] px-3 py-2 font-medium">Time</th>
                  <th className="border-b border-[#21262d] px-3 py-2 font-medium">Domain</th>
                  <th className="border-b border-[#21262d] px-3 py-2 font-medium">Type</th>
                  <th className="border-b border-[#21262d] px-3 py-2 font-medium">Verdict</th>
                  <th className="border-b border-[#21262d] px-3 py-2 font-medium">Source</th>
                  <th className="border-b border-[#21262d] px-3 py-2 font-medium">Latency</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((entry) => (
                  <tr key={entry.id} className="hover:bg-[#1b2028]">
                    <td className="whitespace-nowrap px-3 py-2 text-[#8b949e]">
                      {entry.timestamp.replace('T', ' ').replace('Z', '').slice(11, 19)}
                    </td>
                    <td className="max-w-[280px] truncate px-3 py-2 text-[#f0f6fc]" title={entry.domain}>
                      {entry.domain}
                    </td>
                    <td className="px-3 py-2 text-[#8b949e]">{entry.queryType}</td>
                    <td className="px-3 py-2">
                      <NeoBadge
                        tone={entry.status === 'BLOCKED' ? 'blocked' : entry.status === 'FAILED' ? 'warn' : 'active'}
                      >
                        {entry.status}
                      </NeoBadge>
                    </td>
                    <td className="max-w-[180px] truncate px-3 py-2 text-[#8b949e]" title={entry.reason}>
                      {entry.filterRule || '-'}
                    </td>
                    <td className="px-3 py-2 text-[#8b949e]">
                      {entry.status === 'ALLOWED' ? `${entry.upstreamLatencyMs} ms` : '-'}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </NeoCard>
    </div>
  );
}
