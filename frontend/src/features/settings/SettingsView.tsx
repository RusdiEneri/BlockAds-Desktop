import { useEffect, useState } from 'react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ipc, errorMessage } from '../../lib/ipc';
import type { AppInfo, AppSettings, SafeSearchRow, StartupStatus } from '../../lib/types';

interface SettingsViewProps {
  settings: AppSettings | null;
  safeSearch: SafeSearchRow[];
  startup: StartupStatus | null;
  appInfo: AppInfo | null;
  onChanged: () => void;
}

const FIELD =
  'w-full rounded-xl border border-[#30363d] bg-[#0d1117] px-3 py-2 text-[13px] text-[#f0f6fc] outline-none placeholder:text-[#8b949e] focus:border-[#39d353]';

export function SettingsView({ settings, safeSearch, startup, appInfo, onChanged }: SettingsViewProps) {
  const [url, setUrl] = useState(settings?.upstreamDohUrl ?? '');
  const [bootstrap, setBootstrap] = useState(settings?.bootstrapDns ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!settings) return;
    setUrl(settings.upstreamDohUrl);
    setBootstrap(settings.bootstrapDns);
  }, [settings]);

  async function saveUpstream(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.updateUpstream(url, bootstrap);
      setNotice('Upstream saved and the answer cache was flushed.');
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
      {notice ? <p className="rounded-xl bg-[#163822] px-4 py-2.5 text-[13px] text-[#86efac]">{notice}</p> : null}
      {error ? (
        <p role="alert" className="rounded-xl bg-[#3f1518] px-4 py-2.5 text-[13px] text-[#fca5a5]">
          {error}
        </p>
      ) : null}

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <NeoCard title="Encrypted upstream" subtitle="DNS over HTTPS. Plaintext DNS is never used as a fallback.">
          <form onSubmit={saveUpstream} className="flex flex-col gap-3">
            <div>
              <label htmlFor="doh-url" className="mb-1 block text-[12px] text-[#8b949e]">
                DoH endpoint
              </label>
              <input
                id="doh-url"
                value={url}
                onChange={(event) => setUrl(event.target.value)}
                required
                className={FIELD}
              />
            </div>

            <div>
              <label htmlFor="doh-bootstrap" className="mb-1 block text-[12px] text-[#8b949e]">
                Bootstrap resolver for the endpoint hostname
              </label>
              <input
                id="doh-bootstrap"
                value={bootstrap}
                onChange={(event) => setBootstrap(event.target.value)}
                className={FIELD}
              />
              <p className="mt-1 text-[11px] leading-4 text-[#8b949e]">
                Only used to look up the DoH server itself, never for your own queries.
              </p>
            </div>

            <NeoButton type="submit" disabled={busy}>
              {busy ? 'Saving' : 'Save upstream'}
            </NeoButton>
          </form>
        </NeoCard>

        <NeoCard title="Start with Windows" subtitle="Per-user Run key, no service and no elevation">
          {startup ? (
            <div className="flex flex-col gap-3">
              <div className="flex items-center justify-between gap-3">
                <p className="text-[13px] leading-5 text-[#8b949e]">{startup.message}</p>
                <NeoBadge tone={startup.enabled ? 'active' : 'neutral'}>{startup.enabled ? 'On' : 'Off'}</NeoBadge>
              </div>
              <NeoButton variant="outlined" onClick={() => toggleStartup(!startup.enabled)}>
                {startup.enabled ? 'Disable startup' : 'Enable startup'}
              </NeoButton>
              <p className="break-all text-[11px] leading-4 text-[#8b949e]">{startup.executablePath}</p>
            </div>
          ) : (
            <p className="py-6 text-center text-[13px] text-[#8b949e]">Reading the startup entry.</p>
          )}
        </NeoCard>
      </div>

      <NeoCard title="SafeSearch" subtitle="CNAME rewrite per provider, applied only to the domains listed">
        <ul className="grid grid-cols-1 gap-2 lg:grid-cols-2">
          {safeSearch.map((provider) => (
            <li key={provider.id} className="rounded-xl bg-[#1b2028] px-3 py-3">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="text-[13px] font-medium text-[#f0f6fc]">{provider.name}</h3>
                    <NeoBadge
                      tone={
                        provider.status === 'ACTIVE' ? 'active' : provider.status === 'UNSUPPORTED' ? 'neutral' : 'warn'
                      }
                    >
                      {provider.status}
                    </NeoBadge>
                  </div>
                  <p className="mt-1 text-[11px] leading-4 text-[#8b949e]">
                    {provider.domains.length} domains
                    {provider.target ? ` to ${provider.target}` : ''}
                  </p>
                </div>
                <label className="flex items-center gap-1.5 text-[11px] text-[#8b949e]">
                  <input
                    type="checkbox"
                    checked={provider.enabled}
                    disabled={provider.status === 'UNSUPPORTED'}
                    onChange={(event) => toggleSafeSearch(provider.id, event.target.checked)}
                    className="h-4 w-4 accent-[#39d353]"
                  />
                  On
                </label>
              </div>

              {provider.warning ? (
                <p className="mt-2 rounded-lg bg-[#3a2a10] px-2 py-1.5 text-[11px] leading-4 text-[#ffc107]">
                  {provider.warning}
                </p>
              ) : null}

              <a
                href={provider.docUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="mt-2 inline-block text-[11px] text-[#86efac] underline decoration-dotted underline-offset-2 hover:text-[#39d353]"
              >
                Provider documentation
              </a>
            </li>
          ))}
        </ul>
      </NeoCard>

      {appInfo ? (
        <NeoCard title="Storage" subtitle="Where this install keeps its data">
          <dl className="grid grid-cols-1 gap-3 text-[12px] sm:grid-cols-2">
            <div>
              <dt className="text-[#8b949e]">Data directory</dt>
              <dd className="break-all text-[#f0f6fc]">{appInfo.dataDir}</dd>
            </div>
            <div>
              <dt className="text-[#8b949e]">Mode</dt>
              <dd className="text-[#f0f6fc]">{appInfo.portable ? 'Portable' : 'Installed'}</dd>
            </div>
          </dl>
        </NeoCard>
      ) : null}
    </div>
  );
}
