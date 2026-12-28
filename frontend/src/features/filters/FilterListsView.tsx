import { useState } from 'react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ipc, errorMessage } from '../../lib/ipc';
import type { CatalogRow, FilterList, FilterPreview } from '../../lib/types';

interface FilterListsViewProps {
  lists: FilterList[];
  catalog: CatalogRow[];
  onChanged: () => void;
}

function statusBadge(list: FilterList) {
  if (!list.enabled) return <NeoBadge tone="neutral">Off</NeoBadge>;
  if (list.lastStatus === 'ok') return <NeoBadge tone="active">Indexed</NeoBadge>;
  if (list.lastStatus === 'error') return <NeoBadge tone="blocked">Error</NeoBadge>;
  return <NeoBadge tone="warn">Pending</NeoBadge>;
}

const FIELD =
  'w-full rounded-xl border border-[#30363d] bg-[#0d1117] px-3 py-2 text-[13px] text-[#f0f6fc] outline-none placeholder:text-[#6e7681] focus:border-[#39d353]';

export function FilterListsView({ lists, catalog, onChanged }: FilterListsViewProps) {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showAdd, setShowAdd] = useState(false);
  const [url, setUrl] = useState('');
  const [preview, setPreview] = useState<FilterPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);

  async function run(id: string, action: () => Promise<unknown>, success: string) {
    setBusyId(id);
    setError(null);
    setNotice(null);
    try {
      await action();
      setNotice(success);
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  async function previewUrl() {
    setPreviewing(true);
    setError(null);
    try {
      setPreview(await ipc.previewFilterUrl(url.trim()));
    } catch (err) {
      setPreview(null);
      setError(errorMessage(err));
    } finally {
      setPreviewing(false);
    }
  }

  async function subscribe(sourceUrl: string, name: string, format: string, category: string, description: string) {
    await run(
      sourceUrl,
      () => ipc.addFilterSubscription(name, sourceUrl, format, category, description).then((created: FilterList) => ipc.refreshFilter(created.id)),
      `${name} subscribed.`
    );
    setShowAdd(false);
    setPreview(null);
    setUrl('');
  }

  const active = lists.filter((list) => list.enabled);
  const totalRules = active.reduce((sum, list) => sum + list.ruleCount, 0);

  return (
    <div className="flex flex-col gap-4">
      {notice ? (
        <p className="rounded-xl bg-[#163822] px-4 py-2.5 text-[13px] text-[#86efac]">{notice}</p>
      ) : null}
      {error ? (
        <p role="alert" className="rounded-xl bg-[#3f1518] px-4 py-2.5 text-[13px] text-[#fca5a5]">
          {error}
        </p>
      ) : null}

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_1fr]">
        <NeoCard
          title="Subscriptions"
          subtitle={`${active.length} active lists, ${totalRules.toLocaleString('en-US')} domains`}
          headerAction={
            <div className="flex gap-2">
              <NeoButton
                size="sm"
                variant="outlined"
                disabled={busyId !== null || lists.length === 0}
                onClick={() => run('all', () => ipc.refreshAllFilters(), 'Refresh finished.')}
              >
                {busyId === 'all' ? 'Refreshing' : 'Refresh all'}
              </NeoButton>
              <NeoButton size="sm" variant="tonal" onClick={() => setShowAdd((value) => !value)}>
                {showAdd ? 'Close' : 'Add list'}
              </NeoButton>
            </div>
          }
        >
          {lists.length === 0 ? (
            <p className="py-10 text-center text-[13px] leading-5 text-[#8b949e]">
              No subscriptions yet. Pick one from the catalog, or paste any hosts file URL.
            </p>
          ) : (
            <ul className="flex flex-col gap-2">
              {lists.map((list) => (
                <li key={list.id} className="rounded-xl bg-[#1b2028] px-3 py-3">
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="truncate text-[13px] font-medium text-[#f0f6fc]">{list.name}</h3>
                        {statusBadge(list)}
                      </div>
                      <p className="mt-0.5 break-all text-[11px] leading-4 text-[#6e7681]">{list.sourceUrl}</p>
                    </div>
                    <label className="flex items-center gap-2 text-[12px] text-[#8b949e]">
                      <input
                        type="checkbox"
                        checked={list.enabled}
                        disabled={busyId === list.id}
                        onChange={(event) =>
                          run(
                            list.id,
                            () => ipc.toggleFilterList(list.id, event.target.checked),
                            `${list.name} ${event.target.checked ? 'enabled' : 'disabled'}.`
                          )
                        }
                        className="h-4 w-4 accent-[#39d353]"
                      />
                      Enabled
                    </label>
                  </div>

                  <p className="mt-2 text-[11px] text-[#8b949e]">
                    {list.ruleCount.toLocaleString('en-US')} rules · last ok {shortTime(list.lastSuccessAt)}
                  </p>

                  {list.lastError ? (
                    <p className="mt-2 rounded-lg bg-[#3f1518] px-2 py-1.5 text-[11px] leading-4 text-[#fca5a5]">
                      {list.lastError}
                    </p>
                  ) : null}

                  <div className="mt-2 flex gap-2">
                    <NeoButton
                      size="sm"
                      variant="outlined"
                      disabled={busyId !== null}
                      onClick={() => run(list.id, () => ipc.refreshFilter(list.id), `${list.name} refreshed.`)}
                    >
                      {busyId === list.id ? 'Downloading' : 'Refresh'}
                    </NeoButton>
                    <NeoButton
                      size="sm"
                      variant="text"
                      disabled={busyId !== null}
                      onClick={() => run(list.id, () => ipc.deleteFilterList(list.id), `${list.name} removed.`)}
                    >
                      Remove
                    </NeoButton>
                  </div>
                </li>
              ))}
            </ul>
          )}

          {showAdd ? (
            <div className="mt-3 rounded-xl bg-[#0d1117] p-3">
              <label htmlFor="filter-url" className="mb-1 block text-[12px] text-[#8b949e]">
                Hosts or domain list URL (https only)
              </label>
              <div className="flex gap-2">
                <input
                  id="filter-url"
                  value={url}
                  onChange={(event) => {
                    setUrl(event.target.value);
                    setPreview(null);
                  }}
                  placeholder="https://example.com/hosts.txt"
                  className={FIELD}
                />
                <NeoButton
                  size="sm"
                  variant="tonal"
                  disabled={!url.trim() || previewing}
                  onClick={previewUrl}
                >
                  {previewing ? 'Checking' : 'Inspect'}
                </NeoButton>
              </div>

              {preview ? (
                <div className="mt-3 flex flex-col gap-2 rounded-xl bg-[#161b22] p-3">
                  <p className="text-[13px] font-medium">{preview.detectedName}</p>
                  {preview.description ? (
                    <p className="text-[12px] leading-4 text-[#8b949e]">{preview.description}</p>
                  ) : null}
                  <p className="text-[11px] text-[#6e7681]">
                    {preview.format} format · {preview.ruleCount.toLocaleString('en-US')} domains detected
                  </p>
                  {preview.isAlreadySubscribed ? (
                    <p className="text-[12px] text-[#ffc107]">Already subscribed as {preview.existingSubscription}.</p>
                  ) : (
                    <NeoButton
                      size="sm"
                      onClick={() =>
                        subscribe(preview.normalizedUrl, preview.detectedName, preview.format, 'Custom', preview.description)
                      }
                    >
                      Subscribe
                    </NeoButton>
                  )}
                </div>
              ) : null}
            </div>
          ) : null}
        </NeoCard>

        <NeoCard title="Catalog" subtitle="Curated lists, fetched from the maintainer">
          <ul className="flex flex-col gap-2">
            {catalog.map((item) => (
              <li key={item.id} className="rounded-xl bg-[#1b2028] px-3 py-3">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <h3 className="text-[13px] font-medium text-[#f0f6fc]">{item.name}</h3>
                      <NeoBadge tone="info">{item.category}</NeoBadge>
                    </div>
                    <p className="mt-1 text-[12px] leading-4 text-[#8b949e]">{item.description}</p>
                    <p className="mt-1 text-[11px] text-[#6e7681]">
                      {item.maintainer} · {item.license}
                    </p>
                  </div>
                  {item.isSubscribed ? (
                    <NeoBadge tone="active">Added</NeoBadge>
                  ) : (
                    <NeoButton
                      size="sm"
                      variant="tonal"
                      disabled={busyId !== null}
                      onClick={() =>
                        subscribe(item.sourceUrl, item.name, item.format, item.category, item.description)
                      }
                    >
                      Add
                    </NeoButton>
                  )}
                </div>
              </li>
            ))}
          </ul>
          <p className="mt-3 text-[11px] leading-4 text-[#6e7681]">
            Lists are downloaded over HTTPS from their own host. BlockAds never proxies filter content and never reports
            which lists you use.
          </p>
        </NeoCard>
      </div>
    </div>
  );
}

function shortTime(value: string): string {
  if (!value) return 'never';
  return value.replace('T', ' ').replace('Z', '').slice(0, 16);
}
