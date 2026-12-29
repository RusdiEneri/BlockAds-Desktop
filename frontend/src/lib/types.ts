export interface ProtectionStatus {
  running: boolean;
  armed: boolean;
  systemDns: boolean;
  mode: string;
  state: string;
  listenAddr: string;
  upstreamUrl: string;
  message: string;
}

export interface AppInfo {
  name: string;
  version: string;
  engine: string;
  platform: string;
  dataDir: string;
  portable: boolean;
  elevated: boolean;
  milestone: string;
}

export interface TelemetryStats {
  queriesPerSec: number;
  peakQueriesPerSec: number;
  cacheHitRate: number;
  cachedEntries: number;
  cacheCapacity: number;
  totalAnswers: number;
  totalBlocked: number;
  blockedPercent: number;
  upstreamLatencyMs: number;
  memoryMb: number;
  uptimeSeconds: number;
  breakerOpen: boolean;
  engineVersion: string;
}

export interface LiveEvent {
  id: number;
  time: string;
  domain: string;
  queryType: string;
  status: 'BLOCKED' | 'ALLOWED' | 'FAILED';
  latencyMs: number;
  rule: string;
  clientIp: string;
  appName: string;
  appPath: string;
}

export interface HistoryBucket {
  bucket: string;
  total: number;
  blocked: number;
}

export interface QueryLogEntry {
  id: string;
  timestamp: string;
  domain: string;
  clientIp: string;
  appName: string;
  appPath: string;
  queryType: string;
  status: string;
  upstreamLatencyMs: number;
  filterRule: string;
  reason: string;
}

export interface QueryLogRequest {
  domain: string;
  status: string;
  queryType: string | null;
  appName: string | null;
  hours: number | null;
  limit: number;
  offset: number;
}

export interface FilterList {
  id: string;
  name: string;
  sourceUrl: string;
  enabled: boolean;
  format: string;
  ruleCount: number;
  lastUpdated: string;
  lastAttemptAt: string;
  lastSuccessAt: string;
  lastStatus: string;
  lastError: string;
  description: string;
  category: string;
  starred: boolean;
}

export interface SchedulerStatus {
  intervalHours: number;
  nextUpdateAt: number | null;
}

export interface CatalogRow {
  id: string;
  name: string;
  description: string;
  category: string;
  sourceUrl: string;
  format: string;
  homepage: string;
  maintainer: string;
  license: string;
  isSubscribed: boolean;
  subscribedId: string;
}

export interface FilterPreview {
  sourceUrl: string;
  normalizedUrl: string;
  detectedName: string;
  description: string;
  homepage: string;
  format: string;
  ruleCount: number;
  isAlreadySubscribed: boolean;
  existingSubscription: string;
}

export interface CustomRule {
  id: string;
  domain: string;
  action: string;
  enabled: boolean;
  createdAt: string;
  notes: string;
}

export interface AppSettings {
  upstreamDohUrl: string;
  bootstrapDns: string;
  cacheEnabled: boolean;
  cacheSize: number;
  autoStart: boolean;
  systemDnsIntegrated: boolean;
  filterUpdateIntervalHours: number;
  protectionMode: string;
  firewallEnabled: boolean;
}

export interface RewriteRule {
  domain: string;
  type: string;
  target: string;
  ttl: number;
  enabled: boolean;
}

export interface SafeSearchRow {
  id: string;
  name: string;
  domains: string[];
  target: string;
  docUrl: string;
  enabled: boolean;
  status: string;
  warning: string;
}

export interface StartupStatus {
  supported: boolean;
  enabled: boolean;
  executablePath: string;
  isPathValid: boolean;
  message: string;
}

export interface DiagnosticCheck {
  name: string;
  category: string;
  status: string;
  details: string;
}

export interface UpdateResult {
  subscriptionId: string;
  status: string;
  ruleCount: number;
  message: string;
}

export interface ImportSummary {
  rulesAdded: number;
  rewritesAdded: number;
  subscriptionsAdded: number;
}

export interface FilterUpdateInput {
  id: string;
  name: string;
  sourceUrl: string;
  format: string;
  category: string;
  description: string;
}

export interface AppCandidate {
  appName: string;
  appPath: string;
}

export interface WintunStatus {
  dllFound: boolean;
  dllPath: string;
  elevated: boolean;
  running: boolean;
  adapterName: string;
  virtualIp: string;
  dnsIp: string;
  message: string;
}

export interface FirewallRule {
  id: string;
  appName: string;
  appPath: string;
  enabled: boolean;
  notes: string;
  createdAt: string;
}

export interface FirewallStatus {
  enabled: boolean;
  enforced: boolean;
  elevated: boolean;
  activeFilters: number;
  message: string;
}
