import { useEffect, useMemo, useState } from 'react';
import { Clock, Plus, RefreshCw, Star } from 'lucide-react';
import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import { ToggleSwitch } from '../../components/ToggleSwitch';
import { ipc, errorMessage } from '../../lib/ipc';
import type { Dict } from '../../lib/i18n';
import type { CatalogRow, FilterList, FilterPreview, SchedulerStatus } from '../../lib/types';

interface FilterListsViewProps {
  lists: FilterList[];
  catalog: CatalogRow[];
  onChanged: () => void;
  dict: Dict;
}

const INTERVAL_OPTIONS = [0, 6, 12, 24, 48] as const;

function statusBadge(list: FilterList) {
  if (!list.enabled) return <NeoBadge tone="neutral">Off</NeoBadge>;
  if (list.lastStatus === 'ok') return <NeoBadge tone="active">Indexed</NeoBadge>;
  if (list.lastStatus === 'error') return <NeoBadge tone="blocked">Error</NeoBadge>;
  return <NeoBadge tone="warn">Pending</NeoBadge>;
}

const FIELD =
  'h-9 w-full rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]';

/* Single-layer hairline list inspired by 7.png (zero nested bordered cards). */
export function FilterListsView({ lists, catalog, onChanged, dict }: FilterListsViewProps) {
  const [categoryTab, setCategoryTab] = useState<string>('All');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showAdd, setShowAdd] = useState(false);
  const [url, setUrl] = useState('');
  const [preview, setPreview] = useState<FilterPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [scheduler, setScheduler] = useState<SchedulerStatus | null>(null);

  useEffect(() => {
    let cancelled = false;
    ipc
      .getSchedulerStatus()
      .then((status) => {
        if (!cancelled) setScheduler(status);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const categories = useMemo(() => {
    const names = new Set<string>();
    lists.forEach((l) => names.add(l.category || 'Custom'));
    catalog.forEach((c) => names.add(c.category));
    return ['All', 'Starred', ...Array.from(names)];
  }, [lists, catalog]);

  const starredUrls = useMemo(
    () => new Set(lists.filter((l) => l.starred).map((l) => l.sourceUrl)),
    [lists]
  );

  const visibleLists = useMemo(() => {
    if (categoryTab === 'All') return lists;
    if (categoryTab === 'Starred') return lists.filter((l) => l.starred);
    return lists.filter((l) => (l.category || 'Custom') === categoryTab);
  }, [lists, categoryTab]);

  const visibleCatalog = useMemo(() => {
    if (categoryTab === 'All') return catalog;
    if (categoryTab === 'Starred') return catalog.filter((c) => starredUrls.has(c.sourceUrl));
    return catalog.filter((c) => c.category === categoryTab);
  }, [catalog, categoryTab, starredUrls]);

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

  async function updateInterval(hours: number) {
    setBusyId('scheduler');
    setError(null);
    setNotice(null);
    try {
      const next = await ipc.setFilterUpdateInterval(hours);
      setScheduler(next);
      setNotice(
        hours === 0
          ? 'Automatic filter refresh turned off.'
          : `Filter lists will refresh every ${hours} hours while listening.`
      );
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

  async function subscribe(
    sourceUrl: string,
    name: string,
    format: string,
    category: string,
    description: string
  ) {
    await run(
      sourceUrl,
      () =>
        ipc
          .addFilterSubscription(name, sourceUrl, format, category, description)
          .then((created: FilterList) => ipc.refreshFilter(created.id)),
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

      {/* Flat summary + segmented schedule strip */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--color-border)] pb-3">
        <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1">
          <span className="num text-[14px] font-semibold text-[var(--color-on-surface)]">
            {totalRules.toLocaleString('en-US')} active domains
          </span>
          <span className="text-[12px] text-[var(--color-on-surface-variant)]">
            {active.length} of {lists.length} lists enabled
          </span>
          <span className="mono-data flex items-center gap-1.5 text-[11px] text-[var(--color-on-surface-variant)]">
            <Clock aria-hidden="true" className="h-3.5 w-3.5" />
            {scheduler?.nextUpdateAt
              ? `${dict.nextUpdate} ${formatEpoch(scheduler.nextUpdateAt)}`
              : dict.scheduleOff}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[12px] text-[var(--color-on-surface-variant)]">Auto-update:</span>
          <div className="inline-flex rounded-[7px] border border-[var(--color-border)] bg-[var(--color-surface)] p-0.5">
            {INTERVAL_OPTIONS.map((hours) => {
              const selected = (scheduler?.intervalHours ?? 24) === hours;
              return (
                <button
                  key={hours}
                  type="button"
                  aria-pressed={selected}
                  disabled={busyId === 'scheduler'}
                  onClick={() => void updateInterval(hours)}
                  className={`rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors disabled:opacity-60 ${
                    selected
                      ? 'bg-[var(--color-primary-container)] text-[var(--color-on-primary-container)]'
                      : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
                  }`}
                >
                  {hours === 0 ? dict.scheduleOff : `${hours}h`}
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* Category tabs */}
      <div
        role="tablist"
        aria-label="Filter categories"
        className="flex gap-1 overflow-x-auto border-b border-[var(--color-border)]"
      >
        {categories.map((cat) => {
          const count =
            cat === 'All'
              ? lists.length + catalog.filter((c) => !c.isSubscribed).length
              : cat === 'Starred'
                ? lists.filter((l) => l.starred).length
                : lists.filter((l) => (l.category || 'Custom') === cat).length +
                  catalog.filter((c) => c.category === cat && !c.isSubscribed).length;
          const isActive = categoryTab === cat;
          const label = cat === 'All' ? dict.tabAll : cat === 'Starred' ? dict.tabStarred : cat;
          return (
            <button
              key={cat}
              type="button"
              role="tab"
              aria-selected={isActive}
              onClick={() => setCategoryTab(cat)}
              className={`-mb-px inline-flex shrink-0 items-center gap-1.5 border-b-2 px-3.5 py-2.5 text-[13px] font-medium transition-colors ${
                isActive
                  ? 'border-[var(--color-primary)] text-[var(--color-primary)]'
                  : 'border-transparent text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
              }`}
            >
              <span>{label}</span>
              <span className="mono-data text-[11px] text-[var(--color-on-surface-variant)]">
                {count}
              </span>
            </button>
          );
        })}
      </div>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_1fr]">
        <NeoCard
          title="Subscriptions"
          subtitle="Toggle to enable or pause a list in the active trie"
          noPadding
          headerAction={
            <div className="flex gap-2">
              <NeoButton
                size="sm"
                variant="outlined"
                icon={<RefreshCw aria-hidden="true" className="h-3.5 w-3.5" />}
                disabled={busyId !== null || lists.length === 0}
                onClick={() => run('all', () => ipc.refreshAllFilters(), 'Refresh finished.')}
              >
                {busyId === 'all' ? 'Refreshing' : 'Refresh all'}
              </NeoButton>
              <NeoButton
                size="sm"
                variant="tonal"
                icon={<Plus aria-hidden="true" className="h-3.5 w-3.5" />}
                onClick={() => setShowAdd((value) => !value)}
              >
                {showAdd ? 'Close' : 'Add URL'}
              </NeoButton>
            </div>
          }
        >
          {showAdd ? (
            <div className="border-b border-[var(--color-border)] bg-[var(--color-bg)] px-5 py-4">
              <label
                htmlFor="filter-url"
                className="mb-1.5 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
              >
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
                  size="md"
                  variant="tonal"
                  disabled={!url.trim() || previewing}
                  onClick={() => void previewUrl()}
                >
                  {previewing ? 'Checking' : 'Inspect'}
                </NeoButton>
              </div>

              {preview ? (
                <div className="mt-3 flex flex-wrap items-center justify-between gap-3 border-t border-[var(--color-border)] pt-3">
                  <div className="min-w-0">
                    <p className="text-[13px] font-semibold text-[var(--color-on-surface)]">
                      {preview.detectedName}
                    </p>
                    <p className="mono-data mt-0.5 text-[11px] text-[var(--color-on-surface-variant)]">
                      {preview.format} · {preview.ruleCount.toLocaleString('en-US')} domains
                    </p>
                  </div>
                  {preview.isAlreadySubscribed ? (
                    <NeoBadge tone="warn">Already added</NeoBadge>
                  ) : (
                    <NeoButton
                      size="sm"
                      onClick={() =>
                        void subscribe(
                          preview.normalizedUrl,
                          preview.detectedName,
                          preview.format,
                          'Custom',
                          preview.description
                        )
                      }
                    >
                      Subscribe
                    </NeoButton>
                  )}
                </div>
              ) : null}
            </div>
          ) : null}

          {visibleLists.length === 0 ? (
            <p className="px-5 py-12 text-center text-[13px] leading-5 text-[var(--color-on-surface-variant)]">
              {categoryTab === 'All'
                ? 'No subscriptions yet. Add one from the catalog or paste an HTTPS hosts file URL.'
                : categoryTab === 'Starred'
                  ? 'No starred lists yet. Click the star next to any subscription to pin it here.'
                  : `No subscriptions in ${categoryTab}.`}
            </p>
          ) : (
            <ul className="divide-y divide-[var(--color-border)]">
              {visibleLists.map((list) => (
                <li
                  key={list.id}
                  className="px-5 py-3.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="truncate text-[13.5px] font-semibold text-[var(--color-on-surface)]">
                          {list.name}
                        </h3>
                        {statusBadge(list)}
                      </div>
                      <p className="mono-data mt-1 text-[11.5px] text-[var(--color-on-surface-variant)]">
                        {list.ruleCount.toLocaleString('en-US')} rules · last ok{' '}
                        {shortTime(list.lastSuccessAt)}
                      </p>
                      <p
                        className="mono-data mt-0.5 truncate text-[11px] text-[var(--color-on-surface-variant)]"
                        title={list.sourceUrl}
                      >
                        {list.sourceUrl}
                      </p>
                      {list.lastError ? (
                        <p className="mt-1.5 text-[11.5px] text-[var(--color-danger)]">
                          {list.lastError}
                        </p>
                      ) : null}
                      <div className="mt-2 flex items-center gap-3">
                        <button
                          type="button"
                          disabled={busyId !== null}
                          onClick={() =>
                            void run(
                              list.id,
                              () => ipc.refreshFilter(list.id),
                              `${list.name} refreshed.`
                            )
                          }
                          className="text-[11.5px] font-medium text-[var(--color-primary)] hover:underline disabled:opacity-50"
                        >
                          {busyId === list.id ? 'Downloading...' : 'Refresh'}
                        </button>
                        <button
                          type="button"
                          disabled={busyId !== null}
                          onClick={() =>
                            void run(
                              list.id,
                              () => ipc.deleteFilterList(list.id),
                              `${list.name} removed.`
                            )
                          }
                          className="text-[11.5px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-danger)] disabled:opacity-50"
                        >
                          Remove
                        </button>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-2 pt-0.5">
                      <button
                        type="button"
                        aria-label={list.starred ? `Unstar ${list.name}` : `Star ${list.name}`}
                        aria-pressed={list.starred}
                        disabled={busyId === list.id}
                        onClick={() =>
                          void run(
                            list.id,
                            () => ipc.toggleFilterStar(list.id, !list.starred),
                            list.starred ? `${list.name} unstarred.` : `${list.name} starred.`
                          )
                        }
                        className={`flex h-8 w-8 items-center justify-center rounded-[7px] transition-colors hover:bg-[var(--color-surface-hover)] ${
                          list.starred
                            ? 'text-[var(--color-warn)]'
                            : 'text-[var(--color-on-surface-variant)]'
                        }`}
                      >
                        <Star
                          aria-hidden="true"
                          className="h-4 w-4"
                          fill={list.starred ? 'currentColor' : 'none'}
                        />
                      </button>
                      <ToggleSwitch
                        checked={list.enabled}
                        disabled={busyId === list.id}
                        label={`Toggle ${list.name}`}
                        onChange={(checked) =>
                          void run(
                            list.id,
                            () => ipc.toggleFilterList(list.id, checked),
                            `${list.name} ${checked ? 'enabled' : 'disabled'}.`
                          )
                        }
                      />
                    </div>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </NeoCard>

        <NeoCard
          title="Curated catalog"
          subtitle="Fetched over HTTPS with SSRF checks and 25 MB limit"
          noPadding
        >
          {visibleCatalog.length === 0 ? (
            <p className="px-5 py-12 text-center text-[13px] text-[var(--color-on-surface-variant)]">
              {categoryTab === 'Starred'
                ? 'Starred catalog entries appear here.'
                : `No curated lists in ${categoryTab}.`}
            </p>
          ) : (
            <ul className="divide-y divide-[var(--color-border)]">
              {visibleCatalog.map((item) => (
                <li
                  key={item.id}
                  className="flex items-start justify-between gap-3 px-5 py-3.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <h3 className="text-[13.5px] font-semibold text-[var(--color-on-surface)]">
                        {item.name}
                      </h3>
                      <NeoBadge tone="info">{item.category}</NeoBadge>
                    </div>
                    <p className="mt-1 text-[12px] leading-4 text-[var(--color-on-surface-variant)]">
                      {item.description}
                    </p>
                    <p className="mt-1 text-[11px] text-[var(--color-on-surface-variant)]">
                      {item.maintainer} · {item.license}
                    </p>
                  </div>
                  {item.isSubscribed ? (
                    <NeoBadge tone="active">Added</NeoBadge>
                  ) : (
                    <NeoButton
                      size="sm"
                      variant="outlined"
                      disabled={busyId !== null}
                      onClick={() =>
                        void subscribe(
                          item.sourceUrl,
                          item.name,
                          item.format,
                          item.category,
                          item.description
                        )
                      }
                    >
                      Add
                    </NeoButton>
                  )}
                </li>
              ))}
            </ul>
          )}
        </NeoCard>
      </div>
    </div>
  );
}

function shortTime(value: string): string {
  if (!value) return 'never';
  return value.replace('T', ' ').replace('Z', '').slice(0, 16);
}

function formatEpoch(epochSeconds: number): string {
  const date = new Date(epochSeconds * 1000);
  if (Number.isNaN(date.getTime())) return '--';
  return date.toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}
