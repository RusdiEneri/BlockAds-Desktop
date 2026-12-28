import { useState } from 'react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ipc, errorMessage } from '../../lib/ipc';
import type { CustomRule, RewriteRule } from '../../lib/types';

interface CustomRulesViewProps {
  rules: CustomRule[];
  rewrites: RewriteRule[];
  onChanged: () => void;
}

const FIELD =
  'w-full rounded-xl border border-[#30363d] bg-[#0d1117] px-3 py-2 text-[13px] text-[#f0f6fc] outline-none placeholder:text-[#8b949e] focus:border-[#39d353]';

export function CustomRulesView({ rules, rewrites, onChanged }: CustomRulesViewProps) {
  const [tab, setTab] = useState<'rules' | 'rewrites'>('rules');
  const [domain, setDomain] = useState('');
  const [action, setAction] = useState('BLOCK');
  const [notes, setNotes] = useState('');
  const [rwDomain, setRwDomain] = useState('');
  const [rwType, setRwType] = useState('A');
  const [rwTarget, setRwTarget] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function submitRule(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.addCustomRule(domain, action, notes);
      setNotice(`${domain.toLowerCase()} saved as ${action.toLowerCase()}.`);
      setDomain('');
      setNotes('');
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function submitRewrite(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.saveRewrite({ domain: rwDomain, type: rwType, target: rwTarget, ttl: 60, enabled: true });
      setNotice(`${rwDomain.toLowerCase()} now answers ${rwTarget}.`);
      setRwDomain('');
      setRwTarget('');
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function mutate(action: () => Promise<unknown>, success: string) {
    setError(null);
    setNotice(null);
    try {
      await action();
      setNotice(success);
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

      <div className="flex gap-2">
        {(['rules', 'rewrites'] as const).map((value) => (
          <button
            key={value}
            type="button"
            onClick={() => setTab(value)}
            aria-pressed={tab === value}
            className={`h-9 rounded-full px-4 text-[13px] font-medium transition-colors ${
              tab === value ? 'bg-[#163822] text-[#86efac]' : 'text-[#8b949e] hover:bg-[#21262d] hover:text-[#f0f6fc]'
            }`}
          >
            {value === 'rules' ? 'Allow and block' : 'DNS rewrites'}
          </button>
        ))}
      </div>

      {tab === 'rules' ? (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-[0.9fr_1.2fr]">
          <NeoCard title="New rule" subtitle="Custom rules override every subscribed list">
            <form onSubmit={submitRule} className="flex flex-col gap-3">
              <div>
                <label htmlFor="rule-domain" className="mb-1 block text-[12px] text-[#8b949e]">
                  Domain
                </label>
                <input
                  id="rule-domain"
                  value={domain}
                  onChange={(event) => setDomain(event.target.value)}
                  required
                  placeholder="ads.example.com"
                  className={FIELD}
                />
              </div>

              <fieldset>
                <legend className="mb-1 text-[12px] text-[#8b949e]">Verdict</legend>
                <div className="flex gap-2">
                  {['BLOCK', 'ALLOW'].map((value) => (
                    <button
                      key={value}
                      type="button"
                      onClick={() => setAction(value)}
                      aria-pressed={action === value}
                      className={`h-9 rounded-full px-4 text-[12px] font-medium transition-colors ${
                        action === value
                          ? value === 'BLOCK'
                            ? 'bg-[#3f1518] text-[#fca5a5]'
                            : 'bg-[#163822] text-[#86efac]'
                          : 'text-[#8b949e] hover:bg-[#21262d]'
                      }`}
                    >
                      {value === 'BLOCK' ? 'Block' : 'Allow'}
                    </button>
                  ))}
                </div>
              </fieldset>

              <div>
                <label htmlFor="rule-notes" className="mb-1 block text-[12px] text-[#8b949e]">
                  Note (optional)
                </label>
                <input
                  id="rule-notes"
                  value={notes}
                  onChange={(event) => setNotes(event.target.value)}
                  placeholder="Why this rule exists"
                  className={FIELD}
                />
              </div>

              <NeoButton type="submit" disabled={busy || !domain.trim()}>
                {busy ? 'Saving' : 'Save rule'}
              </NeoButton>
            </form>
          </NeoCard>

          <NeoCard title="Rules" subtitle={`${rules.length} custom entries`}>
            {rules.length === 0 ? (
              <p className="py-10 text-center text-[13px] leading-5 text-[#8b949e]">
                No custom rules yet. Add one to override a list for a single domain.
              </p>
            ) : (
              <ul className="flex max-h-[520px] flex-col gap-2 overflow-y-auto">
                {rules.map((rule) => (
                  <li key={rule.id} className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-[#1b2028] px-3 py-2.5">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <NeoBadge tone={rule.action === 'BLOCK' ? 'blocked' : 'active'}>{rule.action}</NeoBadge>
                        <span className="truncate text-[13px] text-[#f0f6fc]" title={rule.domain}>
                          {rule.domain}
                        </span>
                      </div>
                      {rule.notes ? <p className="mt-1 text-[11px] text-[#8b949e]">{rule.notes}</p> : null}
                    </div>
                    <div className="flex items-center gap-3">
                      <label className="flex items-center gap-1.5 text-[11px] text-[#8b949e]">
                        <input
                          type="checkbox"
                          checked={rule.enabled}
                          onChange={(event) =>
                            mutate(
                              () => ipc.toggleCustomRule(rule.id, event.target.checked),
                              `${rule.domain} ${event.target.checked ? 'enabled' : 'disabled'}.`
                            )
                          }
                          className="h-4 w-4 accent-[#39d353]"
                        />
                        On
                      </label>
                      <NeoButton
                        size="sm"
                        variant="text"
                        onClick={() => mutate(() => ipc.deleteCustomRule(rule.id), `${rule.domain} removed.`)}
                      >
                        Remove
                      </NeoButton>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </NeoCard>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-[0.9fr_1.2fr]">
          <NeoCard title="New rewrite" subtitle="Answers before blocklists and before the cache">
            <form onSubmit={submitRewrite} className="flex flex-col gap-3">
              <div>
                <label htmlFor="rw-domain" className="mb-1 block text-[12px] text-[#8b949e]">
                  Name
                </label>
                <input
                  id="rw-domain"
                  value={rwDomain}
                  onChange={(event) => setRwDomain(event.target.value)}
                  required
                  placeholder="nas.home.arpa"
                  className={FIELD}
                />
              </div>

              <div className="flex gap-2">
                <div className="w-28">
                  <label htmlFor="rw-type" className="mb-1 block text-[12px] text-[#8b949e]">
                    Type
                  </label>
                  <select
                    id="rw-type"
                    value={rwType}
                    onChange={(event) => setRwType(event.target.value)}
                    className={FIELD}
                  >
                    <option value="A">A</option>
                    <option value="AAAA">AAAA</option>
                    <option value="CNAME">CNAME</option>
                  </select>
                </div>
                <div className="flex-1">
                  <label htmlFor="rw-target" className="mb-1 block text-[12px] text-[#8b949e]">
                    Target
                  </label>
                  <input
                    id="rw-target"
                    value={rwTarget}
                    onChange={(event) => setRwTarget(event.target.value)}
                    required
                    placeholder={rwType === 'CNAME' ? 'target.home.arpa' : '192.168.1.10'}
                    className={FIELD}
                  />
                </div>
              </div>

              <NeoButton type="submit" disabled={busy || !rwDomain.trim() || !rwTarget.trim()}>
                {busy ? 'Saving' : 'Save rewrite'}
              </NeoButton>
            </form>
          </NeoCard>

          <NeoCard title="Rewrites" subtitle={`${rewrites.length} local records`}>
            {rewrites.length === 0 ? (
              <p className="py-10 text-center text-[13px] leading-5 text-[#8b949e]">
                No rewrites. Add one to resolve a local hostname without asking the upstream resolver.
              </p>
            ) : (
              <ul className="flex flex-col gap-2">
                {rewrites.map((rule) => (
                  <li
                    key={`${rule.domain}-${rule.type}`}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-[#1b2028] px-3 py-2.5"
                  >
                    <div className="flex flex-wrap items-center gap-2 text-[13px]">
                      <NeoBadge tone="info">{rule.type}</NeoBadge>
                      <span className="text-[#f0f6fc]">{rule.domain}</span>
                      <span className="text-[#8b949e]">to</span>
                      <span className="text-[#86efac]">{rule.target}</span>
                    </div>
                    <NeoButton
                      size="sm"
                      variant="text"
                      onClick={() =>
                        mutate(
                          () => ipc.deleteRewrite(rule.domain, rule.type),
                          `${rule.domain} rewrite removed.`
                        )
                      }
                    >
                      Remove
                    </NeoButton>
                  </li>
                ))}
              </ul>
            )}
          </NeoCard>
        </div>
      )}
    </div>
  );
}
