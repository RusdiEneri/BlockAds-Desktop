import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppCandidate,
  AppInfo,
  AppSettings,
  CatalogRow,
  CustomRule,
  DiagnosticCheck,
  FilterList,
  FilterPreview,
  FilterUpdateInput,
  FirewallRule,
  FirewallStatus,
  HistoryBucket,
  ImportSummary,
  LiveEvent,
  ProtectionStatus,
  QueryLogEntry,
  QueryLogRequest,
  RewriteRule,
  SafeSearchRow,
  SchedulerStatus,
  StartupStatus,
  TelemetryStats,
  UpdateResult,
  WintunStatus,
} from './types';

export const ipc = {
  getAppInfo: () => invoke<AppInfo>('get_app_info'),
  getProtectionStatus: () => invoke<ProtectionStatus>('get_protection_status'),
  setProtection: (enabled: boolean) => invoke<ProtectionStatus>('set_protection', { enabled }),
  setProtectionMode: (mode: 'proxy' | 'wintun') =>
    invoke<ProtectionStatus>('set_protection_mode', { mode }),
  getWintunStatus: () => invoke<WintunStatus>('get_wintun_status'),
  installWintun: () => invoke<WintunStatus>('install_wintun'),
  getTelemetry: () => invoke<TelemetryStats>('get_telemetry'),
  getLiveFeed: () => invoke<LiveEvent[]>('get_live_feed'),

  getQueryLog: (request: QueryLogRequest) =>
    invoke<{ entries: QueryLogEntry[]; total: number }>('get_query_log', { request }),
  exportQueryLog: (request: QueryLogRequest, format: 'csv' | 'json') =>
    invoke<string>('export_query_log', { request, format }),
  getLoggedApps: () => invoke<AppCandidate[]>('get_logged_apps'),
  getAppCandidates: () => invoke<AppCandidate[]>('get_app_candidates'),

  getFirewallStatus: () => invoke<FirewallStatus>('get_firewall_status'),
  getFirewallRules: () => invoke<FirewallRule[]>('get_firewall_rules'),
  setFirewallEnabled: (enabled: boolean) =>
    invoke<FirewallStatus>('set_firewall_enabled', { enabled }),
  addFirewallRule: (appPath: string, notes: string) =>
    invoke<FirewallRule>('add_firewall_rule', { appPath, notes }),
  toggleFirewallRule: (id: string, enabled: boolean) =>
    invoke<void>('toggle_firewall_rule', { id, enabled }),
  deleteFirewallRule: (id: string) => invoke<void>('delete_firewall_rule', { id }),
  getHistory: (hours: number) => invoke<HistoryBucket[]>('get_history', { hours }),
  clearQueryLog: () => invoke<void>('clear_query_log'),
  simulateQuery: (domain: string, queryType = 'A') =>
    invoke<{ domain: string; verdict: string; rcode: number; answerBytes: number }>(
      'simulate_query',
      { domain, queryType }
    ),

  getFilterLists: () => invoke<FilterList[]>('get_filter_lists'),
  getCatalog: () => invoke<CatalogRow[]>('get_catalog'),
  toggleFilterList: (id: string, enabled: boolean) =>
    invoke<FilterList[]>('toggle_filter_list', { id, enabled }),
  toggleFilterStar: (id: string, starred: boolean) =>
    invoke<FilterList[]>('toggle_filter_star', { id, starred }),
  deleteFilterList: (id: string) => invoke<FilterList[]>('delete_filter_list', { id }),
  refreshFilter: (id: string) => invoke<UpdateResult>('refresh_filter', { id }),
  refreshAllFilters: () => invoke<UpdateResult[]>('refresh_all_filters'),
  addFilterSubscription: (
    name: string,
    sourceUrl: string,
    format: string,
    category: string,
    description: string
  ) =>
    invoke<FilterList>('add_filter_subscription', {
      name,
      sourceUrl,
      format,
      category,
      description,
    }),
  updateFilterSubscription: (input: FilterUpdateInput) =>
    invoke<FilterList[]>('update_filter_subscription', { input }),
  previewFilterUrl: (url: string) => invoke<FilterPreview>('preview_filter_url', { url }),
  getSchedulerStatus: () => invoke<SchedulerStatus>('get_scheduler_status'),
  setFilterUpdateInterval: (hours: number) =>
    invoke<SchedulerStatus>('set_filter_update_interval', { hours }),

  getCustomRules: () => invoke<CustomRule[]>('get_custom_rules'),
  addCustomRule: (domain: string, action: string, notes: string) =>
    invoke<CustomRule>('add_custom_rule', { domain, action, notes }),
  upsertCustomRule: (domain: string, action: string, notes: string) =>
    invoke<CustomRule>('upsert_custom_rule', { domain, action, notes }),
  updateCustomRule: (id: string, action: string, notes: string, enabled: boolean) =>
    invoke<void>('update_custom_rule', { id, action, notes, enabled }),
  toggleCustomRule: (id: string, enabled: boolean) =>
    invoke<void>('toggle_custom_rule', { id, enabled }),
  deleteCustomRule: (id: string) => invoke<void>('delete_custom_rule', { id }),

  getSettings: () => invoke<AppSettings>('get_settings'),
  updateUpstream: (url: string, bootstrap: string) =>
    invoke<AppSettings>('update_upstream', { url, bootstrap }),
  exportBackup: () => invoke<string>('export_backup'),
  importBackup: (rawJson: string) => invoke<ImportSummary>('import_backup', { rawJson }),
  checkDnsLeak: () => invoke<DiagnosticCheck[]>('check_dns_leak'),

  getRewrites: () => invoke<RewriteRule[]>('get_rewrites'),
  saveRewrite: (rule: RewriteRule) => invoke<RewriteRule[]>('save_rewrite', { rule }),
  deleteRewrite: (domain: string, recordType: string) =>
    invoke<RewriteRule[]>('delete_rewrite', { domain, recordType }),

  getSafeSearch: () => invoke<SafeSearchRow[]>('get_safe_search'),
  toggleSafeSearch: (providerId: string, enabled: boolean) =>
    invoke<SafeSearchRow[]>('toggle_safe_search', { providerId, enabled }),

  getStartupStatus: () => invoke<StartupStatus>('get_startup_status'),
  setStartWithWindows: (enabled: boolean) =>
    invoke<StartupStatus>('set_start_with_windows', { enabled }),

  runDiagnostics: () => invoke<DiagnosticCheck[]>('run_diagnostics'),

  onQueryEvent: (callback: (event: LiveEvent) => void): Promise<UnlistenFn> =>
    listen<LiveEvent>('query:event', (event) => callback(event.payload)),
  onProtectionChanged: (callback: (status: ProtectionStatus) => void): Promise<UnlistenFn> =>
    listen<ProtectionStatus>('protection:changed', (event) => callback(event.payload)),
  onFiltersUpdated: (callback: () => void): Promise<UnlistenFn> =>
    listen<void>('filters:updated', () => callback()),
};

export function errorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === 'string') return err;
  return 'Unexpected engine error.';
}

export function triggerTextDownload(filename: string, content: string, mime: string) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
