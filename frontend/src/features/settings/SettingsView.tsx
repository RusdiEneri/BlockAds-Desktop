import { useEffect, useRef, useState } from 'react';
import { Check, Download, Pencil, ShieldAlert, ShieldCheck, Upload } from 'lucide-react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ToggleSwitch } from '../../components/ToggleSwitch';
import { ipc, errorMessage, triggerTextDownload } from '../../lib/ipc';
import type { Dict, Locale } from '../../lib/i18n';
import { ACCENTS, type AccentId, type ThemeMode } from '../../lib/theme';
import type {
  AppInfo,
  AppSettings,
  DiagnosticCheck,
  SafeSearchRow,
  StartupStatus,
  WintunStatus,
} from '../../lib/types';

interface SettingsViewProps {
  settings: AppSettings | null;
  safeSearch: SafeSearchRow[];
  startup: StartupStatus | null;
  appInfo: AppInfo | null;
  onOpenDiagnostics: () => void;
  onChanged: () => void;
  themeMode: ThemeMode;
  accent: AccentId;
  locale: Locale;
  onThemeModeChange: (mode: ThemeMode) => void;
  onAccentChange: (accent: AccentId) => void;
  onLocaleChange: (locale: Locale) => void;
  dict: Dict;
}

const BUILTIN_DOH = [
  {
    id: 'caliph',
    name: 'Caliph DoH',
    url: 'https://dns.caliph.dev/dns-query',
    bootstrap: '1.1.1.1',
    description: 'Default encrypted upstream configured for BlockAds Desktop.',
  },
  {
    id: 'cloudflare',
    name: 'Cloudflare DNS',
    url: 'https://cloudflare-dns.com/dns-query',
    bootstrap: '1.1.1.1',
    description: 'Encrypted DNS over HTTPS operated by Cloudflare.',
  },
  {
    id: 'adguard',
    name: 'AdGuard DNS',
    url: 'https://dns.adguard-dns.com/dns-query',
    bootstrap: '94.140.14.14',
    description: 'Ad-filtering upstream resolver over DNS over HTTPS.',
  },
  {
    id: 'quad9',
    name: 'Quad9 DNS',
    url: 'https://dns.quad9.net/dns-query',
    bootstrap: '9.9.9.9',
    description: 'Security-focused recursive resolver with malware blocking.',
  },
] as const;

const FIELD =
  'h-9 w-full rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]';

function checkTone(status: string) {
  if (status === 'PASS') return <NeoBadge tone="active">Pass</NeoBadge>;
  if (status === 'FAIL') return <NeoBadge tone="blocked">Fail</NeoBadge>;
  if (status === 'WARN') return <NeoBadge tone="warn">Warn</NeoBadge>;
  return <NeoBadge tone="neutral">Info</NeoBadge>;
}

export function SettingsView({
  settings,
  safeSearch,
  startup,
  appInfo,
  onOpenDiagnostics,
  onChanged,
  themeMode,
  accent,
  locale,
  onThemeModeChange,
  onAccentChange,
  onLocaleChange,
  dict,
}: SettingsViewProps) {
  const [dnsTab, setDnsTab] = useState<'builtin' | 'custom'>('builtin');
  const [url, setUrl] = useState(settings?.upstreamDohUrl ?? '');
  const [bootstrap, setBootstrap] = useState(settings?.bootstrapDns ?? '');
  const [busy, setBusy] = useState(false);
  const [installingWintun, setInstallingWintun] = useState(false);
  const [wintun, setWintun] = useState<WintunStatus | null>(null);
  const [checkingLeak, setCheckingLeak] = useState(false);
  const [leakChecks, setLeakChecks] = useState<DiagnosticCheck[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    ipc
      .getWintunStatus()
      .then(setWintun)
      .catch(() => undefined);
  }, [settings?.protectionMode]);

  async function switchMode(nextMode: 'proxy' | 'wintun') {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const next = await ipc.setProtectionMode(nextMode);
      setNotice(next.message);
      setWintun(await ipc.getWintunStatus());
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleInstallWintun() {
    setInstallingWintun(true);
    setError(null);
    setNotice(null);
    try {
      const status = await ipc.installWintun();
      setWintun(status);
      setNotice('Verified and installed signed Wintun driver into app data.');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setInstallingWintun(false);
    }
  }

  useEffect(() => {
    if (!settings) return;
    setUrl(settings.upstreamDohUrl);
    setBootstrap(settings.bootstrapDns);
  }, [settings]);

  const activeProvider = BUILTIN_DOH.find((p) => p.url === settings?.upstreamDohUrl);

  async function applyUpstream(nextUrl: string, nextBootstrap: string, label?: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.updateUpstream(nextUrl, nextBootstrap);
      setNotice(
        label
          ? `Switched upstream to ${label} and flushed the answer cache.`
          : 'Upstream saved and the answer cache was flushed.'
      );
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function runLeakCheck() {
    setCheckingLeak(true);
    setError(null);
    try {
      setLeakChecks(await ipc.checkDnsLeak());
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setCheckingLeak(false);
    }
  }

  async function handleExportBackup() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const json = await ipc.exportBackup();
      triggerTextDownload('blockads-backup.json', json, 'application/json;charset=utf-8');
      setNotice('Backup exported to blockads-backup.json.');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleImportFile(event: React.ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) {
      setError('Backup file exceeds 2 MB limit.');
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const rawJson = await file.text();
      const summary = await ipc.importBackup(rawJson);
      setNotice(
        `Imported ${summary.rulesAdded} rules, ${summary.rewritesAdded} rewrites, and ${summary.subscriptionsAdded} subscriptions.`
      );
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function toggleSafeSearch(id: string, enabled: boolean) {
    setError(null);
    setNotice(null);
    try {
      await ipc.toggleSafeSearch(id, enabled);
      setNotice(`SafeSearch ${enabled ? 'enabled' : 'disabled'} for ${id}.`);
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function toggleStartup(enabled: boolean) {
    setError(null);
    setNotice(null);
    try {
      await ipc.setStartWithWindows(enabled);
      setNotice(enabled ? 'BlockAds starts with Windows now.' : 'Startup entry removed.');
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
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

      {/* Asymmetric 2-column desktop settings layout */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.3fr_0.9fr]">
        {/* Left main column: Upstream DNS + SafeSearch */}
        <div className="flex flex-col gap-4">
          <section className="panel overflow-hidden">
            <div className="flex flex-wrap items-start justify-between gap-4 border-b border-[var(--color-border)] px-5 py-4">
              <div className="min-w-0">
                <p className="text-[11.5px] font-medium text-[var(--color-on-surface-variant)]">
                  Active upstream resolver
                </p>
                <h2 className="mt-1 text-[22px] font-bold leading-7 tracking-[-0.02em] text-[var(--color-on-surface)]">
                  {activeProvider?.name ?? 'Custom DoH Server'}
                </h2>
                <p className="mono-data mt-1 break-all text-[12px] text-[var(--color-on-surface-variant)]">
                  {settings?.upstreamDohUrl ?? 'Loading...'}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-2">
                <NeoBadge tone="info">DoH</NeoBadge>
                <button
                  type="button"
                  onClick={() => setDnsTab('custom')}
                  aria-label="Edit bootstrap DNS and custom endpoint"
                  className="flex h-8 w-8 items-center justify-center rounded-[7px] border border-[var(--color-border-strong)] text-[var(--color-on-surface-variant)] hover:bg-[var(--color-surface-elevated)] hover:text-[var(--color-on-surface)]"
                >
                  <Pencil aria-hidden="true" className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--color-border)] bg-[var(--color-bg)] px-5 py-3">
              <div className="flex items-center gap-2 text-[12px]">
                <span className="text-[var(--color-on-surface-variant)]">Bootstrap DNS:</span>
                <span className="mono-data font-medium text-[var(--color-on-surface)]">
                  {settings?.bootstrapDns || '1.1.1.1'}
                </span>
              </div>
              <div className="flex flex-wrap gap-2">
                <NeoButton
                  size="sm"
                  variant="outlined"
                  isLoading={checkingLeak}
                  icon={<ShieldAlert aria-hidden="true" className="h-3.5 w-3.5 text-[var(--color-info)]" />}
                  onClick={() => void runLeakCheck()}
                >
                  {dict.leakCheck}
                </NeoButton>
                <NeoButton
                  size="sm"
                  variant="outlined"
                  icon={<ShieldCheck aria-hidden="true" className="h-3.5 w-3.5 text-[var(--color-primary)]" />}
                  onClick={onOpenDiagnostics}
                >
                  {dict.runDiagnostics}
                </NeoButton>
              </div>
            </div>

            {leakChecks.length > 0 ? (
              <ul className="divide-y divide-[var(--color-border)] border-b border-[var(--color-border)]">
                {leakChecks.map((check) => (
                  <li key={`${check.category}-${check.name}`} className="px-5 py-3">
                    <div className="flex flex-wrap items-center gap-2">
                      {checkTone(check.status)}
                      <span className="text-[12.5px] font-semibold text-[var(--color-on-surface)]">
                        {check.name}
                      </span>
                    </div>
                    <p className="mt-1 text-[12px] leading-4 text-[var(--color-on-surface-variant)]">
                      {check.details}
                    </p>
                  </li>
                ))}
              </ul>
            ) : null}

            {/* Built-in / Custom tabs matching 4.png */}
            <div
              role="tablist"
              aria-label="DNS configuration mode"
              className="flex border-b border-[var(--color-border)]"
            >
              {(
                [
                  { id: 'builtin', label: 'Built-in' },
                  { id: 'custom', label: 'Custom endpoint' },
                ] as const
              ).map((tab) => {
                const active = dnsTab === tab.id;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    onClick={() => setDnsTab(tab.id)}
                    className={`-mb-px flex-1 border-b-2 py-2.5 text-[13px] font-medium transition-colors ${
                      active
                        ? 'border-[var(--color-primary)] text-[var(--color-primary)]'
                        : 'border-transparent text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                    }`}
                  >
                    {tab.label}
                  </button>
                );
              })}
            </div>

            {dnsTab === 'builtin' ? (
              <ul className="divide-y divide-[var(--color-border)]">
                {BUILTIN_DOH.map((provider) => {
                  const selected = settings?.upstreamDohUrl === provider.url;
                  return (
                    <li key={provider.id}>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void applyUpstream(provider.url, provider.bootstrap, provider.name)
                        }
                        className={`flex w-full items-center justify-between gap-3 px-5 py-3.5 text-left transition-colors hover:bg-[var(--color-surface-elevated)] disabled:opacity-60 ${
                          selected ? 'bg-[var(--color-primary-container)]/45' : ''
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-2">
                            <span
                              className={`text-[13.5px] font-semibold ${
                                selected
                                  ? 'text-[var(--color-on-primary-container)]'
                                  : 'text-[var(--color-on-surface)]'
                              }`}
                            >
                              {provider.name}
                            </span>
                            <NeoBadge tone={selected ? 'active' : 'info'}>DoH</NeoBadge>
                          </div>
                          <p className="mt-0.5 text-[12px] text-[var(--color-on-surface-variant)]">
                            {provider.description}
                          </p>
                        </div>
                        {selected ? (
                          <Check
                            aria-hidden="true"
                            className="h-4 w-4 shrink-0 text-[var(--color-primary)]"
                          />
                        ) : null}
                      </button>
                    </li>
                  );
                })}
              </ul>
            ) : (
              <form
                onSubmit={(event) => {
                  event.preventDefault();
                  void applyUpstream(url, bootstrap);
                }}
                className="flex flex-col gap-3.5 px-5 py-4"
              >
                <div>
                  <label
                    htmlFor="doh-url"
                    className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                  >
                    DoH endpoint (https:// or sdns://)
                  </label>
                  <input
                    id="doh-url"
                    value={url}
                    onChange={(event) => setUrl(event.target.value)}
                    placeholder="https://dns.example.com/dns-query or sdns://..."
                    required
                    className={`mono-data ${FIELD} placeholder:font-sans`}
                  />
                </div>

                <div>
                  <label
                    htmlFor="doh-bootstrap"
                    className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                  >
                    Bootstrap resolver IP
                  </label>
                  <input
                    id="doh-bootstrap"
                    value={bootstrap}
                    onChange={(event) => setBootstrap(event.target.value)}
                    className={`mono-data ${FIELD}`}
                  />
                  <p className="mt-1.5 text-[11.5px] leading-4 text-[var(--color-on-surface-variant)]">
                    Used only to resolve the DoH server hostname itself. Only DoH (protocol 0x02)
                    sdns:// stamps are accepted; plaintext DNS is never used as fallback.
                  </p>
                </div>

                <div>
                  <NeoButton type="submit" disabled={busy}>
                    {busy ? 'Saving' : 'Save upstream'}
                  </NeoButton>
                </div>
              </form>
            )}
          </section>

          <NeoCard
            title="SafeSearch"
            subtitle="CNAME rewrite per provider, applied only to listed domains"
            noPadding
          >
            <ul className="divide-y divide-[var(--color-border)]">
              {safeSearch.map((provider) => (
                <li
                  key={provider.id}
                  className="flex items-start justify-between gap-4 px-5 py-3.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <h3 className="text-[13.5px] font-semibold text-[var(--color-on-surface)]">
                        {provider.name}
                      </h3>
                      <NeoBadge
                        tone={
                          provider.status === 'ACTIVE'
                            ? 'active'
                            : provider.status === 'UNSUPPORTED'
                              ? 'neutral'
                              : 'warn'
                        }
                      >
                        {provider.status}
                      </NeoBadge>
                    </div>
                    <p className="mono-data mt-1 text-[11px] text-[var(--color-on-surface-variant)]">
                      {provider.domains.length} domains
                      {provider.target ? ` -> ${provider.target}` : ''}
                    </p>
                    {provider.warning ? (
                      <p className="mt-1 text-[11.5px] text-[var(--color-on-warn-container)]">
                        {provider.warning}
                      </p>
                    ) : null}
                    <a
                      href={provider.docUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="mt-1 inline-block text-[11.5px] text-[var(--color-primary)] hover:underline"
                    >
                      Provider documentation
                    </a>
                  </div>

                  <ToggleSwitch
                    checked={provider.enabled}
                    disabled={provider.status === 'UNSUPPORTED'}
                    label={`Toggle SafeSearch for ${provider.name}`}
                    onChange={(checked) => void toggleSafeSearch(provider.id, checked)}
                  />
                </li>
              ))}
            </ul>
          </NeoCard>
        </div>

        {/* Right rail column: Appearance, Backup, Startup, Storage */}
        <div className="flex flex-col gap-4">
          <NeoCard
            title="Interception mode"
            subtitle="Choose loopback DNS proxy or local virtual VPN (Wintun TUN)"
          >
            <div className="flex flex-col gap-3">
              <div className="grid grid-cols-2 gap-1 rounded-[8px] border border-[var(--color-border)] bg-[var(--color-bg)] p-0.5">
                {(
                  [
                    { id: 'proxy', label: 'Loopback DNS' },
                    { id: 'wintun', label: 'Local VPN (TUN)' },
                  ] as const
                ).map((mode) => {
                  const selected = (settings?.protectionMode ?? 'proxy') === mode.id;
                  return (
                    <button
                      key={mode.id}
                      type="button"
                      aria-pressed={selected}
                      disabled={busy}
                      onClick={() => void switchMode(mode.id)}
                      className={`h-8 rounded-[6px] text-[12px] font-medium transition-colors disabled:opacity-60 ${
                        selected
                          ? 'bg-[var(--color-primary-container)] text-[var(--color-on-primary-container)]'
                          : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                      }`}
                    >
                      {mode.label}
                    </button>
                  );
                })}
              </div>

              {wintun ? (
                <div className="flex flex-col gap-2 text-[12px]">
                  <div className="flex flex-wrap items-center gap-2">
                    <NeoBadge tone={wintun.dllFound ? 'active' : 'warn'}>
                      {wintun.dllFound ? 'wintun.dll ready' : 'wintun.dll missing'}
                    </NeoBadge>
                    <NeoBadge tone={wintun.elevated ? 'active' : 'neutral'}>
                      {wintun.elevated ? 'Admin' : 'Standard user'}
                    </NeoBadge>
                  </div>
                  <p className="leading-5 text-[var(--color-on-surface-variant)]">
                    {wintun.message}
                  </p>
                  {!wintun.dllFound ? (
                    <div>
                      <NeoButton
                        size="sm"
                        variant="tonal"
                        isLoading={installingWintun}
                        onClick={() => void handleInstallWintun()}
                      >
                        Install signed Wintun
                      </NeoButton>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>
          </NeoCard>

          <NeoCard
            title={dict.appearance}
            subtitle="WCAG AA calibrated dark and light palettes"
          >
            <div className="flex flex-col gap-4">
              <div>
                <p className="mb-1.5 text-[12px] font-medium text-[var(--color-on-surface-variant)]">
                  {dict.themeLabel}
                </p>
                <div className="grid grid-cols-3 gap-1 rounded-[8px] border border-[var(--color-border)] bg-[var(--color-bg)] p-0.5">
                  {(
                    [
                      { id: 'dark', label: dict.themeDark },
                      { id: 'light', label: dict.themeLight },
                      { id: 'system', label: dict.themeSystem },
                    ] as const
                  ).map((option) => {
                    const selected = themeMode === option.id;
                    return (
                      <button
                        key={option.id}
                        type="button"
                        aria-pressed={selected}
                        onClick={() => onThemeModeChange(option.id)}
                        className={`h-8 rounded-[6px] text-[12px] font-medium transition-colors ${
                          selected
                            ? 'bg-[var(--color-surface-elevated)] text-[var(--color-on-surface)]'
                            : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                        }`}
                      >
                        {option.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div>
                <p className="mb-1.5 text-[12px] font-medium text-[var(--color-on-surface-variant)]">
                  {dict.accentLabel}
                </p>
                <div className="flex flex-wrap gap-2">
                  {ACCENTS.map((item) => {
                    const selected = accent === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        aria-label={`${dict.accentLabel}: ${item.label}`}
                        aria-pressed={selected}
                        onClick={() => onAccentChange(item.id)}
                        className={`inline-flex h-8 items-center gap-2 rounded-[7px] border px-2.5 text-[12px] font-medium transition-colors ${
                          selected
                            ? 'border-[var(--color-primary)] bg-[var(--color-primary-container)] text-[var(--color-on-primary-container)]'
                            : 'border-[var(--color-border)] bg-[var(--color-bg)] text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                        }`}
                      >
                        <span
                          aria-hidden="true"
                          className="h-2.5 w-2.5 rounded-full"
                          style={{ backgroundColor: item.swatch }}
                        />
                        {item.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div>
                <label
                  htmlFor="app-locale"
                  className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                >
                  {dict.languageLabel}
                </label>
                <select
                  id="app-locale"
                  value={locale}
                  onChange={(event) => onLocaleChange(event.target.value as Locale)}
                  className={FIELD}
                >
                  <option value="en">English</option>
                  <option value="id">Bahasa Indonesia</option>
                </select>
              </div>
            </div>
          </NeoCard>

          <NeoCard title={dict.backupTitle} subtitle={dict.backupSubtitle}>
            <div className="flex flex-col gap-3">
              <p className="text-[12px] leading-5 text-[var(--color-on-surface-variant)]">
                Imports validate HTTPS-only URLs without credentials and keep your active Windows
                system DNS setting unchanged.
              </p>
              <div className="flex flex-wrap gap-2">
                <NeoButton
                  variant="tonal"
                  size="sm"
                  icon={<Download aria-hidden="true" className="h-3.5 w-3.5" />}
                  disabled={busy}
                  onClick={() => void handleExportBackup()}
                >
                  {dict.exportBackup}
                </NeoButton>
                <NeoButton
                  variant="outlined"
                  size="sm"
                  icon={<Upload aria-hidden="true" className="h-3.5 w-3.5" />}
                  disabled={busy}
                  onClick={() => fileRef.current?.click()}
                >
                  {dict.importBackup}
                </NeoButton>
                <input
                  ref={fileRef}
                  type="file"
                  accept=".json,application/json"
                  onChange={(event) => void handleImportFile(event)}
                  className="hidden"
                  aria-hidden="true"
                  tabIndex={-1}
                />
              </div>
            </div>
          </NeoCard>

          <NeoCard title="Start with Windows" subtitle="Per-user HKCU Run key, no elevation">
            {startup ? (
              <div className="flex flex-col gap-2.5">
                <div className="flex items-center justify-between gap-3">
                  <p className="text-[12.5px] leading-5 text-[var(--color-on-surface-variant)]">
                    {startup.message}
                  </p>
                  <ToggleSwitch
                    checked={startup.enabled}
                    label="Start BlockAds Desktop with Windows"
                    onChange={(checked) => void toggleStartup(checked)}
                  />
                </div>
                <p className="mono-data break-all text-[11px] leading-4 text-[var(--color-on-surface-variant)]">
                  {startup.executablePath}
                </p>
              </div>
            ) : (
              <p className="py-4 text-center text-[13px] text-[var(--color-on-surface-variant)]">
                Reading startup entry...
              </p>
            )}
          </NeoCard>

          {appInfo ? (
            <NeoCard title="Storage" subtitle="SQLite database location" noPadding>
              <dl className="divide-y divide-[var(--color-border)] text-[12px]">
                <div className="flex items-center justify-between px-5 py-2.5">
                  <dt className="text-[var(--color-on-surface-variant)]">Mode</dt>
                  <dd className="font-medium text-[var(--color-on-surface)]">
                    {appInfo.portable ? 'Portable' : 'Installed'}
                  </dd>
                </div>
                <div className="px-5 py-3">
                  <dt className="text-[var(--color-on-surface-variant)]">Data directory</dt>
                  <dd className="mono-data mt-1 break-all text-[11.5px] text-[var(--color-on-surface)]">
                    {appInfo.dataDir}
                  </dd>
                </div>
              </dl>
            </NeoCard>
          ) : null}
        </div>
      </div>
    </div>
  );
}
