import { useCallback, useEffect, useRef, useState } from 'react';
import { AlertTriangle, RefreshCw } from 'lucide-react';
import { Sidebar, type NavTab } from './components/Sidebar';
import { SplashScreen } from './components/SplashScreen';
import { NeoBadge } from './components/NeoBadge';
import { DashboardView } from './features/dashboard/DashboardView';
import { QueryLogView } from './features/querylog/QueryLogView';
import { FilterListsView } from './features/filters/FilterListsView';
import { CustomRulesView } from './features/rules/CustomRulesView';
import { SettingsView } from './features/settings/SettingsView';
import { DiagnosticsView } from './features/diagnostics/DiagnosticsView';
import { ipc, errorMessage } from './lib/ipc';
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

const TAB_TITLE: Record<NavTab, string> = {
  dashboard: 'Home',
  querylog: 'Query log',
  filters: 'Filter lists',
  rules: 'Domain rules',
  settings: 'Settings',
  diagnostics: 'Diagnostics',
};

export function App() {
  const [tab, setTab] = useState<NavTab>('dashboard');
  const [showSplash, setShowSplash] = useState(true);
  const [booting, setBooting] = useState(true);
  const [bootError, setBootError] = useState<string | null>(null);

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

  const loadStatic = useCallback(async () => {
    const [info, config, filters, cat, customRules, transforms, startupState, safe] = await Promise.all([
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
    let unlistenQuery: { current?: () => void } = {};
    let unlistenProtection: { current?: () => void } = {};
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
    return () => {
      disposed = true;
      unlistenQuery.current?.();
      unlistenProtection.current?.();
    };
  }, []);

  useEffect(() => {
    const timer = setInterval(() => {
      void loadLive().catch(() => undefined);
    }, 1500);
    return () => clearInterval(timer);
  }, [loadLive]);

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

  async function refreshDiagnostics() {
    setRefreshingDiag(true);
    try {
      setChecks(await ipc.runDiagnostics());
    } catch (err) {
      setActionError(errorMessage(err));
    } finally {
      setRefreshingDiag(false);
    }
  }

  async function reloadLists() {
    const [filters, cat] = await Promise.all([ipc.getFilterLists(), ipc.getCatalog()]);
    setLists(filters);
    setCatalog(cat);
  }

  async function reloadRules() {
    const [customRules, transforms] = await Promise.all([ipc.getCustomRules(), ipc.getRewrites()]);
    setRules(customRules);
    setRewrites(transforms);
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-[#0d1117] text-[#f0f6fc]">
      {showSplash ? (
        <SplashScreen
          version={appInfo?.version ?? '0.5.1'}
          isReady={!booting && !bootError}
          error={bootError}
          onRetry={boot}
          onDismiss={() => setShowSplash(false)}
        />
      ) : null}

      <Sidebar
        currentTab={tab}
        onSelectTab={setTab}
        appVersion={appInfo ? `v${appInfo.version}` : 'v0.5.1'}
        isProtected={status?.systemDns ?? false}
      />

      <div className="flex h-screen min-w-0 flex-1 flex-col overflow-hidden">
        <header className="flex h-16 shrink-0 items-center justify-between gap-4 border-b border-[#21262d] bg-[#0d1117] px-6">
          <div className="min-w-0">
            <h1 className="truncate text-[20px] font-semibold leading-7">{TAB_TITLE[tab]}</h1>
            <p className="truncate text-[12px] leading-4 text-[#8b949e]">
              {status?.systemDns
                ? 'System DNS routed through BlockAds'
                : status?.armed
                  ? 'Listening on loopback only. Windows keeps its own DNS.'
                  : 'Protection is off. Windows keeps its own DNS.'}
            </p>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <NeoBadge tone={status?.systemDns ? 'active' : status?.armed ? 'warn' : 'idle'}>
              {status?.systemDns ? 'Protected' : status?.armed ? 'Loopback only' : 'Unprotected'}
            </NeoBadge>
            <button
              type="button"
              onClick={() => void boot()}
              aria-label="Reload engine state"
              title="Reload engine state"
              className="flex h-10 w-10 items-center justify-center rounded-full text-[#8b949e] transition-colors hover:bg-[#21262d] hover:text-[#f0f6fc] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#39d353]"
            >
              <RefreshCw aria-hidden="true" className={`h-4 w-4 ${booting ? 'animate-spin text-[#39d353]' : ''}`} />
            </button>
          </div>
        </header>

        <main className="flex-1 overflow-y-auto px-6 py-5">
          {bootError && !showSplash ? (
            <div className="mx-auto mt-16 max-w-md rounded-2xl bg-[#3f1518] p-5">
              <div className="flex items-center gap-2 text-[14px] font-semibold text-[#fca5a5]">
                <AlertTriangle aria-hidden="true" className="h-4 w-4" />
                Engine link failed
              </div>
              <p className="mt-2 text-[13px] leading-5 text-[#f0f6fc]">{bootError}</p>
              <button
                type="button"
                onClick={() => void boot()}
                className="mt-4 h-10 rounded-full bg-[#da3633] px-4 text-[13px] font-medium text-white hover:bg-[#e34949]"
              >
                Retry connection
              </button>
            </div>
          ) : (
            <>
              {tab === 'dashboard' ? (
                <DashboardView
                  status={status}
                  telemetry={telemetry}
                  feed={feed}
                  onToggle={toggleProtection}
                  busy={toggling}
                  error={actionError}
                />
              ) : null}

              {tab === 'querylog' ? <QueryLogView feed={feed} /> : null}

              {tab === 'filters' ? (
                <FilterListsView lists={lists} catalog={catalog} onChanged={reloadLists} />
              ) : null}

              {tab === 'rules' ? (
                <CustomRulesView rules={rules} rewrites={rewrites} onChanged={reloadRules} />
              ) : null}

              {tab === 'settings' ? (
                <SettingsView
                  settings={settings}
                  safeSearch={safeSearch}
                  startup={startup}
                  appInfo={appInfo}
                  onChanged={async () => {
                    await loadStatic();
                    await loadLive();
                  }}
                />
              ) : null}

              {tab === 'diagnostics' ? (
                <DiagnosticsView
                  appInfo={appInfo}
                  checks={checks}
                  onRefresh={() => void refreshDiagnostics()}
                  refreshing={refreshingDiag}
                />
              ) : null}
            </>
          )}
        </main>
      </div>
    </div>
  );
}

export default App;
