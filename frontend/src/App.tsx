import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AlertTriangle, Moon, RefreshCw, Sun } from 'lucide-react';
import { Sidebar, type NavTab } from './components/Sidebar';
import { SplashScreen } from './components/SplashScreen';
import { NeoBadge } from './components/NeoBadge';
import { DashboardView } from './features/dashboard/DashboardView';
import { QueryLogView } from './features/querylog/QueryLogView';
import { FilterListsView } from './features/filters/FilterListsView';
import { CustomRulesView } from './features/rules/CustomRulesView';
import { SettingsView } from './features/settings/SettingsView';
import { DiagnosticsView } from './features/diagnostics/DiagnosticsView';
import { FirewallView } from './features/firewall/FirewallView';
import { ipc, errorMessage } from './lib/ipc';
import { getDict, loadLocale, saveLocale, type Locale } from './lib/i18n';
import {
  applyTheme,
  loadAccent,
  loadThemeMode,
  resolveTheme,
  type AccentId,
  type ThemeMode,
} from './lib/theme';
import type {
  AppInfo,
  AppSettings,
  CatalogRow,
  CustomRule,
  DiagnosticCheck,
  FilterList,
  LiveEvent,
  ProtectionStatus,
  RewriteRule,
  SafeSearchRow,
  StartupStatus,
  TelemetryStats,
} from './lib/types';

export function App() {
  const [tab, setTab] = useState<NavTab>('dashboard');
  const [logStatus, setLogStatus] = useState<string>('ALL');
  const [showSplash, setShowSplash] = useState(true);
  const [booting, setBooting] = useState(true);
  const [bootError, setBootError] = useState<string | null>(null);

  const [themeMode, setThemeMode] = useState<ThemeMode>(() => loadThemeMode());
  const [accent, setAccent] = useState<AccentId>(() => loadAccent());
  const [locale, setLocale] = useState<Locale>(() => loadLocale());
  const dict = useMemo(() => getDict(locale), [locale]);
  const resolvedTheme = resolveTheme(themeMode);

  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [status, setStatus] = useState<ProtectionStatus | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetryStats | null>(null);
  const [feed, setFeed] = useState<LiveEvent[]>([]);
  const [lists, setLists] = useState<FilterList[]>([]);
  const [catalog, setCatalog] = useState<CatalogRow[]>([]);
  const [rules, setRules] = useState<CustomRule[]>([]);
  const [rewrites, setRewrites] = useState<RewriteRule[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [safeSearch, setSafeSearch] = useState<SafeSearchRow[]>([]);
  const [startup, setStartup] = useState<StartupStatus | null>(null);
  const [checks, setChecks] = useState<DiagnosticCheck[]>([]);

  const [toggling, setToggling] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [refreshingDiag, setRefreshingDiag] = useState(false);
  const feedRef = useRef<LiveEvent[]>([]);

  const tabTitle: Record<NavTab, string> = {
    dashboard: dict.titleDashboard,
    querylog: dict.titleLogs,
    filters: dict.titleFilters,
    rules: dict.titleRules,
    firewall: dict.titleFirewall,
    settings: dict.titleSettings,
    diagnostics: dict.titleStats,
  };

  useEffect(() => {
    applyTheme(themeMode, accent);
    if (themeMode !== 'system') return;
    const mq = window.matchMedia?.('(prefers-color-scheme: light)');
    if (!mq) return;
    const handler = () => applyTheme('system', accent);
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, [themeMode, accent]);

  useEffect(() => {
    saveLocale(locale);
    document.documentElement.lang = locale;
  }, [locale]);

  const activeRuleCount = useMemo(() => {
    const listRules = lists
      .filter((list) => list.enabled)
      .reduce((sum, list) => sum + list.ruleCount, 0);
    const customCount = rules.filter((rule) => rule.enabled).length;
    return listRules + customCount;
  }, [lists, rules]);

  const loadStatic = useCallback(async () => {
    const [info, config, filters, cat, customRules, transforms, startupState, safe] =
      await Promise.all([
        ipc.getAppInfo(),
        ipc.getSettings(),
        ipc.getFilterLists(),
        ipc.getCatalog(),
        ipc.getCustomRules(),
        ipc.getRewrites(),
        ipc.getStartupStatus(),
        ipc.getSafeSearch(),
      ]);
    setAppInfo(info);
    setSettings(config);
    setLists(filters);
    setCatalog(cat);
    setRules(customRules);
    setRewrites(transforms);
    setStartup(startupState);
    setSafeSearch(safe);
  }, []);

  const loadLive = useCallback(async () => {
    const [protection, stats, live] = await Promise.all([
      ipc.getProtectionStatus(),
      ipc.getTelemetry(),
      ipc.getLiveFeed(),
    ]);
    setStatus(protection);
    setTelemetry(stats);
    feedRef.current = live;
    setFeed(live);
  }, []);

  const reloadLists = useCallback(async () => {
    const [filters, cat] = await Promise.all([ipc.getFilterLists(), ipc.getCatalog()]);
    setLists(filters);
    setCatalog(cat);
  }, []);

  const reloadRules = useCallback(async () => {
    const [customRules, transforms] = await Promise.all([ipc.getCustomRules(), ipc.getRewrites()]);
    setRules(customRules);
    setRewrites(transforms);
  }, []);

  const boot = useCallback(async () => {
    setBooting(true);
    setBootError(null);
    try {
      await Promise.all([loadStatic(), loadLive()]);
    } catch (err) {
      setBootError(errorMessage(err));
    } finally {
      setBooting(false);
    }
  }, [loadStatic, loadLive]);

  useEffect(() => {
    void boot();
  }, [boot]);

  useEffect(() => {
    let disposed = false;
    const unlistenQuery: { current?: () => void } = {};
    const unlistenProtection: { current?: () => void } = {};
    const unlistenFilters: { current?: () => void } = {};
    ipc
      .onQueryEvent((event) => {
        if (disposed) return;
        feedRef.current = [event, ...feedRef.current].slice(0, 200);
        setFeed(feedRef.current);
      })
      .then((fn) => {
        if (disposed) fn();
        else unlistenQuery.current = fn;
      })
      .catch(() => undefined);
    ipc
      .onProtectionChanged((next) => {
        if (disposed) return;
        setStatus(next);
      })
      .then((fn) => {
        if (disposed) fn();
        else unlistenProtection.current = fn;
      })
      .catch(() => undefined);
    ipc
      .onFiltersUpdated(() => {
        if (disposed) return;
        void reloadLists().catch(() => undefined);
      })
      .then((fn) => {
        if (disposed) fn();
        else unlistenFilters.current = fn;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlistenQuery.current?.();
      unlistenProtection.current?.();
      unlistenFilters.current?.();
    };
  }, [reloadLists]);

  useEffect(() => {
    const timer = setInterval(() => {
      void loadLive().catch(() => undefined);
    }, 1500);
    return () => clearInterval(timer);
  }, [loadLive]);

  const refreshDiagnostics = useCallback(async () => {
    setRefreshingDiag(true);
    try {
      setChecks(await ipc.runDiagnostics());
    } catch (err) {
      setActionError(errorMessage(err));
    } finally {
      setRefreshingDiag(false);
    }
  }, []);

  useEffect(() => {
    if (tab === 'diagnostics' && checks.length === 0) {
      void refreshDiagnostics();
    }
  }, [tab, checks.length, refreshDiagnostics]);

  function openLogs(initialStatus: string) {
    setLogStatus(initialStatus);
    setTab('querylog');
  }

  async function toggleProtection(enabled: boolean) {
    setToggling(true);
    setActionError(null);
    try {
      const next = await ipc.setProtection(enabled);
      setStatus(next);
      setTelemetry(await ipc.getTelemetry());
      if (enabled && !next.systemDns) setActionError(next.message);
    } catch (err) {
      setActionError(errorMessage(err));
    } finally {
      setToggling(false);
    }
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-[var(--color-bg)] text-[var(--color-on-surface)]">
      {showSplash ? (
        <SplashScreen
          version={appInfo?.version ?? '0.7.0'}
          isReady={!booting && !bootError}
          error={bootError}
          onRetry={boot}
          onDismiss={() => setShowSplash(false)}
        />
      ) : null}

      <Sidebar
        currentTab={tab}
        onSelectTab={setTab}
        appVersion={appInfo ? `v${appInfo.version}` : 'v0.7.0'}
        isProtected={status?.systemDns ?? false}
        listenAddr={status?.running ? status.listenAddr : undefined}
        breakerOpen={telemetry?.breakerOpen ?? false}
        dict={dict}
      />

      <div className="flex h-screen min-w-0 flex-1 flex-col overflow-hidden">
        <header className="flex h-14 shrink-0 items-center justify-between gap-4 border-b border-[var(--color-border)] bg-[var(--color-surface)] px-5">
          <div className="flex min-w-0 items-baseline gap-3">
            <h1 className="truncate text-[17px] font-semibold leading-6 tracking-[-0.015em]">
              {tabTitle[tab]}
            </h1>
            <p className="hidden truncate text-[12px] text-[var(--color-on-surface-variant)] sm:block">
              {status?.systemDns
                ? dict.subProtected
                : status?.armed
                  ? dict.subLoopback
                  : dict.subUnprotected}
            </p>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <NeoBadge tone={status?.systemDns ? 'active' : status?.armed ? 'warn' : 'idle'}>
              {status?.systemDns
                ? dict.badgeProtected
                : status?.armed
                  ? dict.badgeLoopback
                  : dict.badgeUnprotected}
            </NeoBadge>

            <button
              type="button"
              onClick={() => setThemeMode(resolvedTheme === 'dark' ? 'light' : 'dark')}
              aria-label={
                resolvedTheme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'
              }
              title={resolvedTheme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
              className="flex h-9 w-9 items-center justify-center rounded-[8px] border border-[var(--color-border)] bg-[var(--color-bg)] text-[var(--color-on-surface-variant)] transition-colors hover:border-[var(--color-outline)] hover:text-[var(--color-on-surface)]"
            >
              {resolvedTheme === 'dark' ? (
                <Sun aria-hidden="true" className="h-4 w-4" />
              ) : (
                <Moon aria-hidden="true" className="h-4 w-4" />
              )}
            </button>

            <button
              type="button"
              onClick={() => void boot()}
              aria-label="Reload engine state"
              title="Reload engine state"
              className="flex h-9 w-9 items-center justify-center rounded-[8px] border border-[var(--color-border)] bg-[var(--color-bg)] text-[var(--color-on-surface-variant)] transition-colors hover:border-[var(--color-outline)] hover:text-[var(--color-on-surface)]"
            >
              <RefreshCw
                aria-hidden="true"
                className={`h-4 w-4 ${booting ? 'animate-spin text-[var(--color-primary)]' : ''}`}
              />
            </button>
          </div>
        </header>

        <main className="flex-1 overflow-y-auto px-4 pt-4 pb-20 sm:px-5 md:pb-6">
          {bootError && !showSplash ? (
            <div className="panel mx-auto mt-16 max-w-md border-[var(--color-error-border)] bg-[var(--color-error-container)] p-5">
              <div className="flex items-center gap-2 text-[14px] font-semibold text-[var(--color-on-error-container)]">
                <AlertTriangle aria-hidden="true" className="h-4 w-4" />
                Engine link failed
              </div>
              <p className="mt-2 text-[13px] leading-5 text-[var(--color-on-surface)]">
                {bootError}
              </p>
              <button
                type="button"
                onClick={() => void boot()}
                className="mt-4 h-9 rounded-[8px] bg-[var(--color-danger-fill)] px-4 text-[13px] font-semibold text-white hover:opacity-90"
              >
                Retry connection
              </button>
            </div>
          ) : (
            <div className="mx-auto max-w-[1320px]">
              {tab === 'dashboard' ? (
                <DashboardView
                  status={status}
                  telemetry={telemetry}
                  feed={feed}
                  activeRuleCount={activeRuleCount}
                  onToggle={toggleProtection}
                  onNavigate={setTab}
                  onOpenLogs={openLogs}
                  onRulesChanged={() => void reloadRules()}
                  busy={toggling}
                  error={actionError}
                  dict={dict}
                />
              ) : null}

              {tab === 'querylog' ? (
                <QueryLogView
                  feed={feed}
                  initialStatus={logStatus}
                  onStatusChange={setLogStatus}
                  onRulesChanged={() => void reloadRules()}
                  dict={dict}
                />
              ) : null}

              {tab === 'filters' ? (
                <FilterListsView
                  lists={lists}
                  catalog={catalog}
                  onChanged={() => void reloadLists()}
                  dict={dict}
                />
              ) : null}

              {tab === 'rules' ? (
                <CustomRulesView
                  rules={rules}
                  rewrites={rewrites}
                  onChanged={() => void reloadRules()}
                  dict={dict}
                />
              ) : null}

              {tab === 'firewall' ? <FirewallView /> : null}

              {tab === 'settings' ? (
                <SettingsView
                  settings={settings}
                  safeSearch={safeSearch}
                  startup={startup}
                  appInfo={appInfo}
                  onOpenDiagnostics={() => setTab('diagnostics')}
                  onChanged={async () => {
                    await loadStatic();
                    await loadLive();
                  }}
                  themeMode={themeMode}
                  accent={accent}
                  locale={locale}
                  onThemeModeChange={setThemeMode}
                  onAccentChange={setAccent}
                  onLocaleChange={setLocale}
                  dict={dict}
                />
              ) : null}

              {tab === 'diagnostics' ? (
                <DiagnosticsView
                  appInfo={appInfo}
                  telemetry={telemetry}
                  checks={checks}
                  onRefresh={() => void refreshDiagnostics()}
                  refreshing={refreshingDiag}
                />
              ) : null}
            </div>
          )}
        </main>
      </div>
    </div>
  );
}

export default App;
