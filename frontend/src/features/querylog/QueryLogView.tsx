import { useEffect, useState } from 'react';
import { Download, Search, Trash2 } from 'lucide-react';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ipc, errorMessage, triggerTextDownload } from '../../lib/ipc';
import type { Dict } from '../../lib/i18n';
import type { AppCandidate, LiveEvent, QueryLogEntry } from '../../lib/types';

interface QueryLogViewProps {
  feed: LiveEvent[];
  initialStatus: string;
  onStatusChange: (status: string) => void;
  onRulesChanged: () => void;
  dict: Dict;
}

const QTYPES = ['ALL', 'A', 'AAAA', 'HTTPS', 'CNAME', 'TXT'] as const;

export function QueryLogView({
  feed,
  initialStatus,
  onStatusChange,
  onRulesChanged,
  dict,
}: QueryLogViewProps) {
  const [domain, setDomain] = useState('');
  const [status, setStatus] = useState<string>(initialStatus || 'ALL');
  const [queryType, setQueryType] = useState<string>('ALL');
  const [appFilter, setAppFilter] = useState<string>('ALL');
  const [loggedApps, setLoggedApps] = useState<AppCandidate[]>([]);
  const [hoursFilter, setHoursFilter] = useState<string>('');
  const [entries, setEntries] = useState<QueryLogEntry[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [exporting, setExporting] = useState<'csv' | 'json' | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const verdictTabs = [
    { id: 'ALL', label: dict.tabAll, color: 'var(--color-primary)' },
    { id: 'BLOCKED', label: dict.blocked, color: 'var(--color-danger)' },
    { id: 'ALLOWED', label: 'Allowed', color: 'var(--color-info)' },
    { id: 'FAILED', label: 'Failed', color: 'var(--color-warn)' },
  ] as const;

  useEffect(() => {
    setStatus(initialStatus || 'ALL');
  }, [initialStatus]);

  const latestEventId = feed[0]?.id ?? 0;
  const qtypeParam = queryType === 'ALL' ? null : queryType;
  const appParam = appFilter === 'ALL' ? null : appFilter;
  const hoursParam = hoursFilter ? Number(hoursFilter) : null;

  useEffect(() => {
    ipc
      .getLoggedApps()
      .then(setLoggedApps)
      .catch(() => undefined);
  }, [latestEventId]);

  useEffect(() => {
    let cancelled = false;
    const timer = setTimeout(() => {
      setLoading(true);
      ipc
        .getQueryLog({
          domain,
          status,
          queryType: qtypeParam,
          appName: appParam,
          hours: hoursParam,
          limit: 200,
          offset: 0,
        })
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
    }, 300);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [domain, status, qtypeParam, appParam, hoursParam, latestEventId]);

  function selectStatus(next: string) {
    setStatus(next);
    onStatusChange(next);
  }

  async function clearLog() {
    setNotice(null);
    try {
      await ipc.clearQueryLog();
      const fresh = await ipc.getQueryLog({
        domain,
        status,
        queryType: qtypeParam,
        appName: appParam,
        hours: hoursParam,
        limit: 200,
        offset: 0,
      });
      setEntries(fresh.entries);
      setTotal(fresh.total);
      setError(null);
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function exportLog(format: 'csv' | 'json') {
    setExporting(format);
    setError(null);
    setNotice(null);
    try {
      const payload = await ipc.exportQueryLog(
        {
          domain,
          status,
          queryType: qtypeParam,
          appName: appParam,
          hours: hoursParam,
          limit: 5000,
          offset: 0,
        },
        format
      );
      const mime = format === 'csv' ? 'text/csv;charset=utf-8' : 'application/json;charset=utf-8';
      triggerTextDownload(`blockads-query-log.${format}`, payload, mime);
      setNotice(`Exported filtered query log as ${format.toUpperCase()}.`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setExporting(null);
    }
  }

  async function blockApp(appPath: string, appName: string) {
    setError(null);
    setNotice(null);
    try {
      await ipc.addFirewallRule(appPath, 'Blocked from query log');
      setNotice(`Added WFP firewall rule for ${appName}.`);
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function quickRule(targetDomain: string, action: 'BLOCK' | 'ALLOW') {
    setError(null);
    setNotice(null);
    try {
      await ipc.upsertCustomRule(targetDomain, action, 'From query log');
      setNotice(`${targetDomain} set to ${action.toLowerCase()}.`);
      onRulesChanged();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  const inputClass =
    'h-9 rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]';

  return (
    <div className="flex flex-col gap-3">
      {notice ? (
        <p className="rounded-[10px] border border-[var(--color-ok-border)] bg-[var(--color-ok-container)] px-4 py-2 text-[13px] text-[var(--color-on-ok-container)]">
          {notice}
        </p>
      ) : null}
      {error ? (
        <p
          role="alert"
          className="rounded-[10px] border border-[var(--color-error-border)] bg-[var(--color-error-container)] px-4 py-2 text-[13px] text-[var(--color-on-error-container)]"
        >
          {error}
        </p>
      ) : null}

      <section className="panel overflow-hidden">
        {/* Verdict tabs matching 5.png cleanly inside the console header */}
        <div
          role="tablist"
          aria-label="Query verdict filter"
          className="flex border-b border-[var(--color-border)]"
        >
          {verdictTabs.map((tab) => {
            const active = status === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => selectStatus(tab.id)}
                className={`-mb-px flex-1 border-b-2 px-3 py-3 text-[13px] font-medium transition-colors ${
                  active
                    ? 'text-[var(--color-on-surface)]'
                    : 'border-transparent text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                }`}
                style={active ? { borderColor: tab.color, color: tab.color } : undefined}
              >
                {tab.label}
              </button>
            );
          })}
        </div>

        {/* Filter & export toolbar */}
        <div className="flex flex-col gap-3 border-b border-[var(--color-border)] px-5 py-3.5 lg:flex-row lg:items-end lg:justify-between">
          <div className="grid flex-1 grid-cols-1 gap-3 sm:grid-cols-[1fr_140px_110px_120px]">
            <div>
              <label
                htmlFor="log-domain"
                className="mb-1 block text-[11px] font-medium text-[var(--color-on-surface-variant)]"
              >
                {dict.searchDomain}
              </label>
              <div className="relative">
                <Search
                  aria-hidden="true"
                  className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--color-on-surface-variant)]"
                />
                <input
                  id="log-domain"
                  value={domain}
                  onChange={(event) => setDomain(event.target.value)}
                  placeholder="analytics"
                  className={`w-full pl-8 ${inputClass}`}
                />
              </div>
            </div>

            <div>
              <label
                htmlFor="log-app"
                className="mb-1 block text-[11px] font-medium text-[var(--color-on-surface-variant)]"
              >
                App
              </label>
              <select
                id="log-app"
                value={appFilter}
                onChange={(event) => setAppFilter(event.target.value)}
                className={`w-full ${inputClass}`}
              >
                <option value="ALL">All apps</option>
                {loggedApps.map((app) => (
                  <option key={app.appName} value={app.appName}>
                    {app.appName}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label
                htmlFor="log-qtype"
                className="mb-1 block text-[11px] font-medium text-[var(--color-on-surface-variant)]"
              >
                {dict.recordType}
              </label>
              <select
                id="log-qtype"
                value={queryType}
                onChange={(event) => setQueryType(event.target.value)}
                className={`w-full ${inputClass}`}
              >
                {QTYPES.map((q) => (
                  <option key={q} value={q}>
                    {q === 'ALL' ? dict.tabAll : q}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label
                htmlFor="log-hours"
                className="mb-1 block text-[11px] font-medium text-[var(--color-on-surface-variant)]"
              >
                {dict.timeRange}
              </label>
              <select
                id="log-hours"
                value={hoursFilter}
                onChange={(event) => setHoursFilter(event.target.value)}
                className={`w-full ${inputClass}`}
              >
                <option value="">{dict.allTime}</option>
                <option value="1">1h</option>
                <option value="24">24h</option>
                <option value="168">7d</option>
              </select>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <span className="mono-data mr-1 text-[11px] text-[var(--color-on-surface-variant)]">
              {loading ? 'Loading...' : `${total.toLocaleString('en-US')} rows`}
            </span>
            <NeoButton
              variant="outlined"
              size="sm"
              icon={<Download aria-hidden="true" className="h-3.5 w-3.5" />}
              disabled={exporting !== null || total === 0}
              onClick={() => void exportLog('csv')}
            >
              {dict.exportCsv}
            </NeoButton>
            <NeoButton
              variant="outlined"
              size="sm"
              icon={<Download aria-hidden="true" className="h-3.5 w-3.5" />}
              disabled={exporting !== null || total === 0}
              onClick={() => void exportLog('json')}
            >
              {dict.exportJson}
            </NeoButton>
            <NeoButton
              variant="text"
              size="sm"
              icon={<Trash2 aria-hidden="true" className="h-3.5 w-3.5" />}
              onClick={() => void clearLog()}
              disabled={entries.length === 0}
            >
              {dict.clearLog}
            </NeoButton>
          </div>
        </div>

        {/* Empty / Loading states */}
        {entries.length === 0 && !loading ? (
          <div className="px-6 py-16 text-center">
            <p className="text-[14px] font-medium text-[var(--color-on-surface)]">
              {domain || status !== 'ALL' || qtypeParam || hoursParam
                ? 'No queries match these filters'
                : 'No recorded queries yet'}
            </p>
            <p className="mt-1 text-[12px] text-[var(--color-on-surface-variant)]">
              {domain || status !== 'ALL' || qtypeParam || hoursParam
                ? 'Clear the domain search or switch to All to inspect stored history.'
                : 'Queries appear here as soon as DNS traffic hits the local listener.'}
            </p>
          </div>
        ) : (
          <>
            {/* Dense desktop data table (md+) */}
            <div className="hidden overflow-x-auto md:block">
              <table className="w-full border-collapse text-left">
                <thead>
                  <tr className="border-b border-[var(--color-border)] bg-[var(--color-bg)] text-[11px] font-medium text-[var(--color-on-surface-variant)]">
                    <th className="py-2.5 pl-5 pr-3">Time</th>
                    <th className="px-3 py-2.5">Domain</th>
                    <th className="px-3 py-2.5">App</th>
                    <th className="px-3 py-2.5">Type</th>
                    <th className="px-3 py-2.5">RTT</th>
                    <th className="px-3 py-2.5">Rule / Reason</th>
                    <th className="px-3 py-2.5">Verdict</th>
                    <th className="py-2.5 pl-3 pr-5 text-right">Override</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--color-border)] text-[12.5px]">
                  {entries.map((entry) => {
                    const isBlocked = entry.status === 'BLOCKED';
                    const isFailed = entry.status === 'FAILED';
                    return (
                      <tr
                        key={entry.id}
                        className="transition-colors hover:bg-[var(--color-surface-elevated)]"
                      >
                        <td className="mono-data whitespace-nowrap py-2.5 pl-5 pr-3 text-[11.5px] text-[var(--color-on-surface-variant)]">
                          {entry.timestamp.replace('T', ' ').replace('Z', '').slice(11, 19)}
                        </td>
                        <td
                          className="mono-data max-w-[260px] truncate px-3 py-2.5 font-medium text-[var(--color-on-surface)]"
                          title={entry.domain}
                        >
                          {entry.domain}
                        </td>
                        <td
                          className="mono-data max-w-[140px] truncate px-3 py-2.5 text-[11.5px] text-[var(--color-on-surface-variant)]"
                          title={entry.appPath || entry.clientIp}
                        >
                          {entry.appName || entry.clientIp}
                        </td>
                        <td className="px-3 py-2.5">
                          <span className="mono-data rounded-[4px] bg-[var(--color-surface-elevated)] px-1.5 py-0.5 text-[11px] text-[var(--color-on-surface-variant)]">
                            {entry.queryType}
                          </span>
                        </td>
                        <td className="mono-data whitespace-nowrap px-3 py-2.5 text-[11.5px] text-[var(--color-on-surface-variant)]">
                          {entry.status === 'ALLOWED' ? `${entry.upstreamLatencyMs}ms` : '--'}
                        </td>
                        <td
                          className="max-w-[200px] truncate px-3 py-2.5 text-[11.5px] text-[var(--color-on-surface-variant)]"
                          title={entry.reason || entry.filterRule}
                        >
                          {entry.filterRule || entry.reason || '--'}
                        </td>
                        <td className="px-3 py-2.5">
                          <NeoBadge tone={isBlocked ? 'blocked' : isFailed ? 'warn' : 'active'}>
                            {isBlocked ? dict.blocked : isFailed ? 'Failed' : 'Allowed'}
                          </NeoBadge>
                        </td>
                        <td className="whitespace-nowrap py-2.5 pl-3 pr-5 text-right">
                          <div className="inline-flex gap-1">
                            <button
                              type="button"
                              onClick={() => void quickRule(entry.domain, 'BLOCK')}
                              className="rounded-[5px] border border-[var(--color-error-border)] px-2 py-0.5 text-[11px] font-medium text-[var(--color-on-error-container)] transition-colors hover:bg-[var(--color-error-container)]"
                            >
                              {dict.blockAction}
                            </button>
                            <button
                              type="button"
                              onClick={() => void quickRule(entry.domain, 'ALLOW')}
                              className="rounded-[5px] border border-[var(--color-ok-border)] px-2 py-0.5 text-[11px] font-medium text-[var(--color-on-ok-container)] transition-colors hover:bg-[var(--color-ok-container)]"
                            >
                              {dict.allowAction}
                            </button>
                            {entry.appPath ? (
                              <button
                                type="button"
                                title={`Block all traffic from ${entry.appName}`}
                                onClick={() => void blockApp(entry.appPath, entry.appName)}
                                className="rounded-[5px] border border-[var(--color-border-strong)] px-2 py-0.5 text-[11px] font-medium text-[var(--color-on-surface-variant)] transition-colors hover:text-[var(--color-on-surface)]"
                              >
                                Block app
                              </button>
                            ) : null}
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>

            {/* Compact hairline-divided rows for narrow screens (< md) */}
            <ul className="divide-y divide-[var(--color-border)] md:hidden">
              {entries.map((entry) => {
                const isBlocked = entry.status === 'BLOCKED';
                const isFailed = entry.status === 'FAILED';
                return (
                  <li key={entry.id} className="flex flex-col gap-2 px-4 py-3">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <p
                          className="mono-data truncate text-[13px] font-medium text-[var(--color-on-surface)]"
                          title={entry.domain}
                        >
                          {entry.domain}
                        </p>
                        <p className="mono-data mt-0.5 text-[11px] text-[var(--color-on-surface-variant)]">
                          {entry.timestamp.replace('T', ' ').replace('Z', '').slice(11, 19)}
                          {entry.appName ? ` · ${entry.appName}` : ''} · {entry.queryType}
                        </p>
                      </div>
                      <NeoBadge tone={isBlocked ? 'blocked' : isFailed ? 'warn' : 'active'}>
                        {isBlocked ? dict.blocked : isFailed ? 'Failed' : 'Allowed'}
                      </NeoBadge>
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-[11px] text-[var(--color-on-surface-variant)]">
                        {entry.filterRule || entry.reason || '--'}
                      </span>
                      <div className="flex shrink-0 gap-1.5">
                        <button
                          type="button"
                          onClick={() => void quickRule(entry.domain, 'BLOCK')}
                          className="rounded-[5px] border border-[var(--color-error-border)] px-2.5 py-1 text-[11px] font-medium text-[var(--color-on-error-container)]"
                        >
                          {dict.blockAction}
                        </button>
                        <button
                          type="button"
                          onClick={() => void quickRule(entry.domain, 'ALLOW')}
                          className="rounded-[5px] border border-[var(--color-ok-border)] px-2.5 py-1 text-[11px] font-medium text-[var(--color-on-ok-container)]"
                        >
                          {dict.allowAction}
                        </button>
                      </div>
                    </div>
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </section>
    </div>
  );
}
