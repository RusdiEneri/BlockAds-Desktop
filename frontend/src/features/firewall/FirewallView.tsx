import { useCallback, useEffect, useMemo, useState } from 'react';
import { RefreshCw, Search } from 'lucide-react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ToggleSwitch } from '../../components/ToggleSwitch';
import { ipc, errorMessage } from '../../lib/ipc';
import type { AppCandidate, FirewallRule, FirewallStatus } from '../../lib/types';

const FIELD =
  'h-9 w-full rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]';

export function FirewallView() {
  const [status, setStatus] = useState<FirewallStatus | null>(null);
  const [rules, setRules] = useState<FirewallRule[]>([]);
  const [candidates, setCandidates] = useState<AppCandidate[]>([]);
  const [appSearch, setAppSearch] = useState('');
  const [manualPath, setManualPath] = useState('');
  const [notes, setNotes] = useState('');
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    try {
      const [fwStatus, fwRules, apps] = await Promise.all([
        ipc.getFirewallStatus(),
        ipc.getFirewallRules(),
        ipc.getAppCandidates(),
      ]);
      setStatus(fwStatus);
      setRules(fwRules);
      setCandidates(apps);
    } catch (err) {
      setError(errorMessage(err));
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const blockedPaths = useMemo(
    () => new Set(rules.map((r) => r.appPath.toLowerCase())),
    [rules]
  );

  const filteredCandidates = useMemo(() => {
    const q = appSearch.trim().toLowerCase();
    if (!q) return candidates;
    return candidates.filter(
      (c) => c.appName.toLowerCase().includes(q) || c.appPath.toLowerCase().includes(q)
    );
  }, [candidates, appSearch]);

  async function toggleMaster(enabled: boolean) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const next = await ipc.setFirewallEnabled(enabled);
      setStatus(next);
      setNotice(next.message);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function addRule(path: string, noteText: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const created = await ipc.addFirewallRule(path, noteText);
      setNotice(`Blocked outbound traffic for ${created.appName}.`);
      setManualPath('');
      setNotes('');
      await loadAll();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function toggleRule(rule: FirewallRule, enabled: boolean) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.toggleFirewallRule(rule.id, enabled);
      setNotice(`${rule.appName} ${enabled ? 'blocked' : 'paused'}.`);
      await loadAll();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function removeRule(rule: FirewallRule) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.deleteFirewallRule(rule.id);
      setNotice(`Removed firewall rule for ${rule.appName}.`);
      await loadAll();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-4">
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

      <section className="panel flex flex-wrap items-center justify-between gap-4 px-5 py-4">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-[15px] font-semibold text-[var(--color-on-surface)]">
              Windows Filtering Platform (WFP)
            </h2>
            <NeoBadge
              tone={
                status?.enforced
                  ? 'active'
                  : status?.enabled && !status?.elevated
                    ? 'warn'
                    : 'neutral'
              }
            >
              {status?.enforced
                ? `${status.activeFilters} filters active`
                : status?.enabled && !status?.elevated
                  ? 'Needs Admin'
                  : 'Paused'}
            </NeoBadge>
          </div>
          <p className="mt-1 text-[12px] leading-5 text-[var(--color-on-surface-variant)]">
            {status?.message ??
              'Uses a dynamic WFP session so Windows removes every block rule automatically if the app closes or crashes.'}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-3">
          <NeoButton
            size="sm"
            variant="outlined"
            icon={<RefreshCw aria-hidden="true" className="h-3.5 w-3.5" />}
            onClick={() => void loadAll()}
            disabled={busy}
          >
            Rescan apps
          </NeoButton>
          <ToggleSwitch
            checked={status?.enabled ?? false}
            disabled={busy}
            label="Toggle per-app WFP firewall"
            onChange={(checked) => void toggleMaster(checked)}
          />
        </div>
      </section>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[0.95fr_1.15fr]">
        <div className="flex flex-col gap-4">
          <NeoCard
            title="Block executable path"
            subtitle="Blocks outbound IPv4 and IPv6 connections for a specific .exe"
          >
            <form
              onSubmit={(event) => {
                event.preventDefault();
                void addRule(manualPath, notes);
              }}
              className="flex flex-col gap-3"
            >
              <div>
                <label
                  htmlFor="fw-path"
                  className="mb-1 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                >
                  Executable path
                </label>
                <input
                  id="fw-path"
                  value={manualPath}
                  onChange={(event) => setManualPath(event.target.value)}
                  placeholder="C:\Program Files\App\app.exe"
                  required
                  className={`mono-data ${FIELD} placeholder:font-sans`}
                />
              </div>
              <div>
                <label
                  htmlFor="fw-notes"
                  className="mb-1 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                >
                  Note (optional)
                </label>
                <input
                  id="fw-notes"
                  value={notes}
                  onChange={(event) => setNotes(event.target.value)}
                  placeholder="Reason for blocking"
                  className={FIELD}
                />
              </div>
              <div>
                <NeoButton type="submit" disabled={busy || !manualPath.trim()}>
                  Block app
                </NeoButton>
              </div>
            </form>
          </NeoCard>

          <NeoCard
            title="Saved firewall rules"
            subtitle={`${rules.length} app rule(s)`}
            noPadding
          >
            {rules.length === 0 ? (
              <p className="px-5 py-10 text-center text-[13px] text-[var(--color-on-surface-variant)]">
                No blocked apps yet. Pick a running app or paste an executable path.
              </p>
            ) : (
              <ul className="divide-y divide-[var(--color-border)]">
                {rules.map((rule) => (
                  <li
                    key={rule.id}
                    className="flex items-start justify-between gap-3 px-5 py-3 transition-colors hover:bg-[var(--color-surface-elevated)]"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <NeoBadge tone={rule.enabled ? 'blocked' : 'neutral'}>
                          {rule.enabled ? 'BLOCK' : 'PAUSED'}
                        </NeoBadge>
                        <span className="text-[13px] font-semibold text-[var(--color-on-surface)]">
                          {rule.appName}
                        </span>
                      </div>
                      <p
                        className="mono-data mt-1 truncate text-[11px] text-[var(--color-on-surface-variant)]"
                        title={rule.appPath}
                      >
                        {rule.appPath}
                      </p>
                      {rule.notes ? (
                        <p className="mt-0.5 text-[11px] text-[var(--color-on-surface-variant)]">
                          {rule.notes}
                        </p>
                      ) : null}
                    </div>
                    <div className="flex shrink-0 items-center gap-2.5">
                      <ToggleSwitch
                        checked={rule.enabled}
                        disabled={busy}
                        label={`Toggle firewall rule for ${rule.appName}`}
                        onChange={(checked) => void toggleRule(rule, checked)}
                      />
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void removeRule(rule)}
                        className="text-[12px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-danger)] disabled:opacity-50"
                      >
                        Remove
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </NeoCard>
        </div>

        <NeoCard
          title="Detected apps"
          subtitle="Active socket owners and apps seen in Query Log"
          noPadding
        >
          <div className="border-b border-[var(--color-border)] px-5 py-2.5">
            <div className="relative">
              <Search
                aria-hidden="true"
                className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--color-on-surface-variant)]"
              />
              <input
                value={appSearch}
                onChange={(event) => setAppSearch(event.target.value)}
                placeholder="Search detected executables"
                aria-label="Search detected executables"
                className={`pl-8 ${FIELD}`}
              />
            </div>
          </div>

          {filteredCandidates.length === 0 ? (
            <p className="px-5 py-12 text-center text-[13px] text-[var(--color-on-surface-variant)]">
              No matching apps found. Click Rescan apps to refresh socket owners.
            </p>
          ) : (
            <ul className="max-h-[540px] divide-y divide-[var(--color-border)] overflow-y-auto">
              {filteredCandidates.map((app) => {
                const blocked = blockedPaths.has(app.appPath.toLowerCase());
                return (
                  <li
                    key={app.appPath}
                    className="flex items-center justify-between gap-3 px-5 py-2.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-[13px] font-medium text-[var(--color-on-surface)]">
                        {app.appName}
                      </p>
                      <p
                        className="mono-data truncate text-[11px] text-[var(--color-on-surface-variant)]"
                        title={app.appPath}
                      >
                        {app.appPath}
                      </p>
                    </div>
                    {blocked ? (
                      <NeoBadge tone="blocked">Blocked</NeoBadge>
                    ) : (
                      <NeoButton
                        size="sm"
                        variant="outlined"
                        disabled={busy}
                        onClick={() => void addRule(app.appPath, 'Added from detected apps')}
                      >
                        Block
                      </NeoButton>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </NeoCard>
      </div>
    </div>
  );
}
