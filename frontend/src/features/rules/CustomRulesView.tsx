import { useState } from 'react';
import { Pencil } from 'lucide-react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ToggleSwitch } from '../../components/ToggleSwitch';
import { ipc, errorMessage } from '../../lib/ipc';
import type { Dict } from '../../lib/i18n';
import type { CustomRule, RewriteRule } from '../../lib/types';

interface CustomRulesViewProps {
  rules: CustomRule[];
  rewrites: RewriteRule[];
  onChanged: () => void;
  dict: Dict;
}

const FIELD =
  'h-9 w-full rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]';

export function CustomRulesView({ rules, rewrites, onChanged, dict }: CustomRulesViewProps) {
  const [tab, setTab] = useState<'rules' | 'rewrites'>('rules');
  const [domain, setDomain] = useState('');
  const [action, setAction] = useState('BLOCK');
  const [notes, setNotes] = useState('');
  const [editingRuleId, setEditingRuleId] = useState<string | null>(null);
  const [editAction, setEditAction] = useState('BLOCK');
  const [editNotes, setEditNotes] = useState('');
  const [editEnabled, setEditEnabled] = useState(true);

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

  async function saveRuleEdit(rule: CustomRule) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.updateCustomRule(rule.id, editAction, editNotes, editEnabled);
      setNotice(`${rule.domain} updated to ${editAction.toLowerCase()}.`);
      setEditingRuleId(null);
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
      await ipc.saveRewrite({
        domain: rwDomain,
        type: rwType,
        target: rwTarget,
        ttl: 60,
        enabled: true,
      });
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

  async function mutate(fn: () => Promise<unknown>, success: string) {
    setError(null);
    setNotice(null);
    try {
      await fn();
      setNotice(success);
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

      <div
        role="tablist"
        aria-label="Rule type"
        className="flex gap-1 border-b border-[var(--color-border)]"
      >
        {(
          [
            { id: 'rules', label: 'Allow and block', count: rules.length },
            { id: 'rewrites', label: 'DNS rewrites', count: rewrites.length },
          ] as const
        ).map((value) => {
          const active = tab === value.id;
          return (
            <button
              key={value.id}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setTab(value.id)}
              className={`-mb-px inline-flex items-center gap-1.5 border-b-2 px-4 py-2.5 text-[13px] font-medium transition-colors ${
                active
                  ? 'border-[var(--color-primary)] text-[var(--color-primary)]'
                  : 'border-transparent text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
              }`}
            >
              <span>{value.label}</span>
              <span className="mono-data text-[11px] text-[var(--color-on-surface-variant)]">
                {value.count}
              </span>
            </button>
          );
        })}
      </div>

      {tab === 'rules' ? (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-[0.75fr_1.4fr]">
          <NeoCard title="New rule" subtitle="Custom rules override every subscribed list">
            <form onSubmit={(event) => void submitRule(event)} className="flex flex-col gap-3.5">
              <div>
                <label
                  htmlFor="rule-domain"
                  className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                >
                  Domain
                </label>
                <input
                  id="rule-domain"
                  value={domain}
                  onChange={(event) => setDomain(event.target.value)}
                  required
                  placeholder="ads.example.com"
                  className={`mono-data ${FIELD} placeholder:font-sans`}
                />
              </div>

              <fieldset>
                <legend className="mb-1.5 text-[12px] font-medium text-[var(--color-on-surface-variant)]">
                  Verdict
                </legend>
                <div className="grid grid-cols-2 gap-1 rounded-[8px] border border-[var(--color-border)] bg-[var(--color-bg)] p-0.5">
                  {(['BLOCK', 'ALLOW'] as const).map((value) => {
                    const selected = action === value;
                    return (
                      <button
                        key={value}
                        type="button"
                        onClick={() => setAction(value)}
                        aria-pressed={selected}
                        className={`h-8 rounded-[6px] text-[12px] font-semibold transition-colors ${
                          selected
                            ? value === 'BLOCK'
                              ? 'bg-[var(--color-error-container)] text-[var(--color-on-error-container)]'
                              : 'bg-[var(--color-ok-container)] text-[var(--color-on-ok-container)]'
                            : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                        }`}
                      >
                        {value === 'BLOCK' ? dict.blockAction : dict.allowAction}
                      </button>
                    );
                  })}
                </div>
              </fieldset>

              <div>
                <label
                  htmlFor="rule-notes"
                  className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                >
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

          <NeoCard title={dict.navRules} subtitle={`${rules.length} custom entries`} noPadding>
            {rules.length === 0 ? (
              <p className="px-5 py-12 text-center text-[13px] leading-5 text-[var(--color-on-surface-variant)]">
                No custom rules yet. Add a domain on the left to override a filter list.
              </p>
            ) : (
              <ul className="max-h-[540px] divide-y divide-[var(--color-border)] overflow-y-auto">
                {rules.map((rule) => {
                  const isEditing = editingRuleId === rule.id;
                  return (
                    <li
                      key={rule.id}
                      className="px-5 py-3 transition-colors hover:bg-[var(--color-surface-elevated)]"
                    >
                      {isEditing ? (
                        <form
                          onSubmit={(event) => {
                            event.preventDefault();
                            void saveRuleEdit(rule);
                          }}
                          className="flex flex-col gap-2.5"
                        >
                          <p className="mono-data text-[13px] font-semibold text-[var(--color-on-surface)]">
                            {rule.domain}
                          </p>
                          <div className="grid grid-cols-1 gap-2 sm:grid-cols-[150px_1fr]">
                            <select
                              aria-label="Rule action"
                              value={editAction}
                              onChange={(event) => setEditAction(event.target.value)}
                              className={FIELD}
                            >
                              <option value="BLOCK">BLOCK</option>
                              <option value="ALLOW">ALLOW</option>
                            </select>
                            <input
                              aria-label="Rule note"
                              value={editNotes}
                              onChange={(event) => setEditNotes(event.target.value)}
                              placeholder="Note (optional)"
                              className={FIELD}
                            />
                          </div>
                          <div className="flex flex-wrap gap-2">
                            <NeoButton type="submit" size="sm" disabled={busy}>
                              Save
                            </NeoButton>
                            <NeoButton
                              size="sm"
                              variant="text"
                              disabled={busy}
                              onClick={() => setEditingRuleId(null)}
                            >
                              Cancel
                            </NeoButton>
                          </div>
                        </form>
                      ) : (
                        <div className="flex flex-wrap items-center justify-between gap-3">
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <NeoBadge tone={rule.action === 'BLOCK' ? 'blocked' : 'active'}>
                                {rule.action}
                              </NeoBadge>
                              <span
                                className="mono-data truncate text-[13px] font-medium text-[var(--color-on-surface)]"
                                title={rule.domain}
                              >
                                {rule.domain}
                              </span>
                            </div>
                            {rule.notes ? (
                              <p className="mt-1 text-[11.5px] text-[var(--color-on-surface-variant)]">
                                {rule.notes}
                              </p>
                            ) : null}
                          </div>
                          <div className="flex shrink-0 items-center gap-3">
                            <ToggleSwitch
                              checked={rule.enabled}
                              label={`Toggle rule ${rule.domain}`}
                              onChange={(checked) =>
                                void mutate(
                                  () => ipc.toggleCustomRule(rule.id, checked),
                                  `${rule.domain} ${checked ? 'enabled' : 'disabled'}.`
                                )
                              }
                            />
                            <button
                              type="button"
                              aria-label={`Edit rule ${rule.domain}`}
                              onClick={() => {
                                setEditingRuleId(rule.id);
                                setEditAction(rule.action);
                                setEditNotes(rule.notes);
                                setEditEnabled(rule.enabled);
                              }}
                              className="inline-flex items-center gap-1 text-[12px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]"
                            >
                              <Pencil aria-hidden="true" className="h-3 w-3" />
                              Edit
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                void mutate(
                                  () => ipc.deleteCustomRule(rule.id),
                                  `${rule.domain} removed.`
                                )
                              }
                              className="text-[12px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-danger)]"
                            >
                              Remove
                            </button>
                          </div>
                        </div>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </NeoCard>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-[0.75fr_1.4fr]">
          <NeoCard
            title="Save rewrite"
            subtitle="Answers before SafeSearch, blocklists, and cache"
          >
            <form onSubmit={(event) => void submitRewrite(event)} className="flex flex-col gap-3.5">
              <div>
                <label
                  htmlFor="rw-domain"
                  className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                >
                  Hostname
                </label>
                <input
                  id="rw-domain"
                  value={rwDomain}
                  onChange={(event) => setRwDomain(event.target.value)}
                  required
                  placeholder="nas.home.arpa"
                  className={`mono-data ${FIELD} placeholder:font-sans`}
                />
              </div>

              <div className="grid grid-cols-[100px_1fr] gap-2">
                <div>
                  <label
                    htmlFor="rw-type"
                    className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                  >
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
                <div>
                  <label
                    htmlFor="rw-target"
                    className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                  >
                    Target
                  </label>
                  <input
                    id="rw-target"
                    value={rwTarget}
                    onChange={(event) => setRwTarget(event.target.value)}
                    required
                    placeholder={rwType === 'CNAME' ? 'target.home.arpa' : '192.168.1.10'}
                    className={`mono-data ${FIELD} placeholder:font-sans`}
                  />
                </div>
              </div>

              <NeoButton type="submit" disabled={busy || !rwDomain.trim() || !rwTarget.trim()}>
                {busy ? 'Saving' : 'Save rewrite'}
              </NeoButton>
            </form>
          </NeoCard>

          <NeoCard title="Rewrites" subtitle={`${rewrites.length} local records`} noPadding>
            {rewrites.length === 0 ? (
              <p className="px-5 py-12 text-center text-[13px] leading-5 text-[var(--color-on-surface-variant)]">
                No rewrites. Add one on the left to answer a local hostname without asking upstream.
              </p>
            ) : (
              <ul className="divide-y divide-[var(--color-border)]">
                {rewrites.map((rule) => (
                  <li
                    key={`${rule.domain}-${rule.type}`}
                    className="flex flex-wrap items-center justify-between gap-2 px-5 py-3 transition-colors hover:bg-[var(--color-surface-elevated)]"
                  >
                    <div className="flex flex-wrap items-center gap-2 text-[13px]">
                      <NeoBadge tone="info">{rule.type}</NeoBadge>
                      <span className="mono-data font-medium text-[var(--color-on-surface)]">
                        {rule.domain}
                      </span>
                      <span className="text-[var(--color-on-surface-variant)]">to</span>
                      <span className="mono-data text-[var(--color-on-ok-container)]">
                        {rule.target}
                      </span>
                    </div>
                    <div className="flex items-center gap-3">
                      <button
                        type="button"
                        onClick={() => {
                          setRwDomain(rule.domain);
                          setRwType(rule.type);
                          setRwTarget(rule.target);
                        }}
                        className="inline-flex items-center gap-1 text-[12px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]"
                      >
                        <Pencil aria-hidden="true" className="h-3 w-3" />
                        Edit
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          void mutate(
                            () => ipc.deleteRewrite(rule.domain, rule.type),
                            `${rule.domain} rewrite removed.`
                          )
                        }
                        className="text-[12px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-danger)]"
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
      )}
    </div>
  );
}
