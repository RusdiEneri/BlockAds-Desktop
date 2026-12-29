import { useEffect, useMemo, useState } from 'react';
import { Clock, Pencil, Plus, RefreshCw, Search, Star } from 'lucide-react';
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
const FORMAT_OPTIONS = [
  { id: 'auto', label: 'Auto detect' },
  { id: 'adblock', label: 'Adblock (||domain^)' },
  { id: 'hosts', label: 'Hosts (0.0.0.0 / 127.0.0.1)' },
  { id: 'domains', label: 'Plain domains' },
] as const;

function statusBadge(list: FilterList) {
  if (!list.enabled) return <NeoBadge tone="neutral">Off</NeoBadge>;
  if (list.lastStatus === 'ok') return <NeoBadge tone="active">Indexed</NeoBadge>;
  if (list.lastStatus === 'error') return <NeoBadge tone="blocked">Error</NeoBadge>;
  return <NeoBadge tone="warn">Pending</NeoBadge>;
}

const FIELD =
  'h-9 w-full rounded-[8px] border border-[var(--color-border-strong)] bg-[var(--color-bg)] px-3 text-[13px] text-[var(--color-on-surface)] outline-none placeholder:text-[var(--color-on-surface-variant)] focus:border-[var(--color-primary)]';

/* Single-layer hairline list inspired by 7.png with full CRUD (Create, Read, Edit, Toggle, Star, Delete). */
export function FilterListsView({ lists, catalog, onChanged, dict }: FilterListsViewProps) {
  const [categoryTab, setCategoryTab] = useState<string>('All');
  const [search, setSearch] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showAdd, setShowAdd] = useState(false);
  const [url, setUrl] = useState('');
  const [customFormat, setCustomFormat] = useState('auto');
  const [preview, setPreview] = useState<FilterPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [scheduler, setScheduler] = useState<SchedulerStatus | null>(null);

  const [editingId, setEditingId] = useState<string | null>(null);
  const [editName, setEditName] = useState('');
  const [editUrl, setEditUrl] = useState('');
  const [editFormat, setEditFormat] = useState('auto');
  const [editCategory, setEditCategory] = useState('Custom');
  const [editDesc, setEditDesc] = useState('');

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

  const query = search.trim().toLowerCase();

  const visibleLists = useMemo(() => {
    const byTab =
      categoryTab === 'All'
        ? lists
        : categoryTab === 'Starred'
          ? lists.filter((l) => l.starred)
          : lists.filter((l) => (l.category || 'Custom') === categoryTab);
    if (!query) return byTab;
    return byTab.filter(
      (l) =>
        l.name.toLowerCase().includes(query) ||
        l.sourceUrl.toLowerCase().includes(query) ||
        (l.category || '').toLowerCase().includes(query)
    );
  }, [lists, categoryTab, query]);

  const visibleCatalog = useMemo(() => {
    if (categoryTab === 'All') return catalog;
    if (categoryTab === 'Starred') return catalog.filter((c) => starredUrls.has(c.sourceUrl));
    return catalog.filter((c) => c.category === categoryTab);
  }, [catalog, categoryTab, starredUrls]);

  const failedLists = useMemo(
    () => lists.filter((l) => l.enabled && l.lastStatus === 'error'),
    [lists]
  );

  async function run(id: string, action: () => Promise<unknown>, success: string) {
    setBusyId(id);
    setError(null);
    setNotice(null);
    try {
      await action();
      setNotice(success);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
      onChanged();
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
    setNotice(null);
    try {
      const result = await ipc.previewFilterUrl(url.trim());
      setPreview(result);
      setCustomFormat(result.format || 'auto');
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
    setBusyId(sourceUrl);
    setError(null);
    setNotice(null);
    try {
      const created = await ipc.addFilterSubscription(
        name,
        sourceUrl,
        format || 'auto',
        category,
        description
      );
      const updated = await ipc.refreshFilter(created.id);
      setNotice(`${created.name}: ${updated.message}`);
      setShowAdd(false);
      setPreview(null);
      setUrl('');
      setCustomFormat('auto');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
      onChanged();
    }
  }

  async function retryFailed() {
    if (failedLists.length === 0) return;
    setBusyId('retry-failed');
    setError(null);
    setNotice(null);
    let ok = 0;
    let errCount = 0;
    let lastErr = '';
    for (const item of failedLists) {
      try {
        await ipc.refreshFilter(item.id);
        ok += 1;
      } catch (err) {
        errCount += 1;
        lastErr = errorMessage(err);
      }
    }
    setBusyId(null);
    onChanged();
    if (errCount === 0) {
      setNotice(`Retried ${ok} list(s); all updated cleanly.`);
    } else {
      setError(`${ok} succeeded, ${errCount} failed. Last error: ${lastErr}`);
    }
  }

  function startEdit(list: FilterList) {
    setEditingId(list.id);
    setEditName(list.name);
    setEditUrl(list.sourceUrl);
    setEditFormat(list.format || 'auto');
    setEditCategory(list.category || 'Custom');
    setEditDesc(list.description || '');
    setError(null);
    setNotice(null);
  }

  async function saveEdit(listId: string, refreshAfter: boolean) {
    setBusyId(listId);
    setError(null);
    setNotice(null);
    try {
      await ipc.updateFilterSubscription({
        id: listId,
        name: editName.trim(),
        sourceUrl: editUrl.trim(),
        format: editFormat,
        category: editCategory.trim() || 'Custom',
        description: editDesc.trim(),
      });
      if (refreshAfter) {
        const res = await ipc.refreshFilter(listId);
        setNotice(`${editName.trim() || 'Subscription'} saved. ${res.message}`);
      } else {
        setNotice(`${editName.trim() || 'Subscription'} updated.`);
      }
      setEditingId(null);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
      onChanged();
    }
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

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.18fr_1fr]">
        <NeoCard
          title="Subscriptions"
          subtitle="Supports Adblock (||domain^), hosts, and plain domain lists"
          noPadding
          headerAction={
            <div className="flex flex-wrap gap-2">
              {failedLists.length > 0 ? (
                <NeoButton
                  size="sm"
                  variant="outlined"
                  disabled={busyId !== null}
                  onClick={() => void retryFailed()}
                >
                  {busyId === 'retry-failed' ? 'Retrying' : `Retry failed (${failedLists.length})`}
                </NeoButton>
              ) : null}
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
            <div className="flex flex-col gap-3 border-b border-[var(--color-border)] bg-[var(--color-bg)] px-5 py-4">
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_180px]">
                <div>
                  <label
                    htmlFor="filter-url"
                    className="mb-1 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                  >
                    Filter list URL (https only)
                  </label>
                  <input
                    id="filter-url"
                    value={url}
                    onChange={(event) => {
                      setUrl(event.target.value);
                      setPreview(null);
                    }}
                    placeholder="https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/ultimate.txt"
                    className={`mono-data ${FIELD} placeholder:font-sans`}
                  />
                </div>
                <div>
                  <label
                    htmlFor="filter-format"
                    className="mb-1 block text-[12px] font-medium text-[var(--color-on-surface-variant)]"
                  >
                    Format
                  </label>
                  <select
                    id="filter-format"
                    value={customFormat}
                    onChange={(event) => setCustomFormat(event.target.value)}
                    className={FIELD}
                  >
                    {FORMAT_OPTIONS.map((opt) => (
                      <option key={opt.id} value={opt.id}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="flex flex-wrap gap-2">
                <NeoButton
                  size="sm"
                  variant="outlined"
                  disabled={!url.trim() || previewing || busyId !== null}
                  onClick={() => void previewUrl()}
                >
                  {previewing ? 'Inspecting' : 'Inspect'}
                </NeoButton>
                <NeoButton
                  size="sm"
                  disabled={!url.trim() || busyId !== null}
                  onClick={() =>
                    void subscribe(
                      preview?.normalizedUrl ?? url.trim(),
                      preview?.detectedName ?? '',
                      customFormat,
                      'Custom',
                      preview?.description ?? ''
                    )
                  }
                >
                  {busyId ? 'Adding...' : 'Add & fetch'}
                </NeoButton>
              </div>

              {preview ? (
                <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--color-border)] pt-3">
                  <div className="min-w-0">
                    <p className="text-[13px] font-semibold text-[var(--color-on-surface)]">
                      {preview.detectedName}
                    </p>
                    <p className="mono-data mt-0.5 text-[11px] text-[var(--color-on-surface-variant)]">
                      Detected format: {preview.format} · {preview.ruleCount.toLocaleString('en-US')}{' '}
                      domains ready (cached for instant subscribe)
                    </p>
                  </div>
                  {preview.isAlreadySubscribed ? (
                    <NeoBadge tone="warn">Already added</NeoBadge>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : null}

          {lists.length > 0 ? (
            <div className="border-b border-[var(--color-border)] px-5 py-2.5">
              <div className="relative">
                <Search
                  aria-hidden="true"
                  className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--color-on-surface-variant)]"
                />
                <input
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  placeholder="Filter subscriptions by name or URL"
                  aria-label="Filter subscriptions"
                  className={`pl-8 ${FIELD}`}
                />
              </div>
            </div>
          ) : null}

          {visibleLists.length === 0 ? (
            <p className="px-5 py-12 text-center text-[13px] leading-5 text-[var(--color-on-surface-variant)]">
              {lists.length === 0
                ? 'No subscriptions yet. Add one from the catalog or paste an HTTPS filter list URL.'
                : query
                  ? 'No subscriptions match that search.'
                  : categoryTab === 'Starred'
                    ? 'No starred lists yet. Click the star next to any subscription to pin it here.'
                    : `No subscriptions in ${categoryTab}.`}
            </p>
          ) : (
            <ul className="divide-y divide-[var(--color-border)]">
              {visibleLists.map((list) => {
                const isEditing = editingId === list.id;
                return (
                  <li
                    key={list.id}
                    className="px-5 py-3.5 transition-colors hover:bg-[var(--color-surface-elevated)]"
                  >
                    {isEditing ? (
                      <form
                        onSubmit={(event) => {
                          event.preventDefault();
                          void saveEdit(list.id, false);
                        }}
                        className="flex flex-col gap-3"
                      >
                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                          <div>
                            <label
                              htmlFor={`edit-name-${list.id}`}
                              className="mb-1 block text-[11px] text-[var(--color-on-surface-variant)]"
                            >
                              Name
                            </label>
                            <input
                              id={`edit-name-${list.id}`}
                              value={editName}
                              onChange={(event) => setEditName(event.target.value)}
                              className={FIELD}
                              required
                            />
                          </div>
                          <div>
                            <label
                              htmlFor={`edit-cat-${list.id}`}
                              className="mb-1 block text-[11px] text-[var(--color-on-surface-variant)]"
                            >
                              Category
                            </label>
                            <input
                              id={`edit-cat-${list.id}`}
                              value={editCategory}
                              onChange={(event) => setEditCategory(event.target.value)}
                              className={FIELD}
                            />
                          </div>
                        </div>

                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_180px]">
                          <div>
                            <label
                              htmlFor={`edit-url-${list.id}`}
                              className="mb-1 block text-[11px] text-[var(--color-on-surface-variant)]"
                            >
                              Source URL (https)
                            </label>
                            <input
                              id={`edit-url-${list.id}`}
                              value={editUrl}
                              onChange={(event) => setEditUrl(event.target.value)}
                              className={`mono-data ${FIELD}`}
                              required
                            />
                          </div>
                          <div>
                            <label
                              htmlFor={`edit-fmt-${list.id}`}
                              className="mb-1 block text-[11px] text-[var(--color-on-surface-variant)]"
                            >
                              Format
                            </label>
                            <select
                              id={`edit-fmt-${list.id}`}
                              value={editFormat}
                              onChange={(event) => setEditFormat(event.target.value)}
                              className={FIELD}
                            >
                              {FORMAT_OPTIONS.map((opt) => (
                                <option key={opt.id} value={opt.id}>
                                  {opt.label}
                                </option>
                              ))}
                            </select>
                          </div>
                        </div>

                        <div>
                          <label
                            htmlFor={`edit-desc-${list.id}`}
                            className="mb-1 block text-[11px] text-[var(--color-on-surface-variant)]"
                          >
                            Description
                          </label>
                          <input
                            id={`edit-desc-${list.id}`}
                            value={editDesc}
                            onChange={(event) => setEditDesc(event.target.value)}
                            className={FIELD}
                          />
                        </div>

                        <div className="flex flex-wrap gap-2">
                          <NeoButton
                            size="sm"
                            disabled={busyId !== null}
                            onClick={() => void saveEdit(list.id, true)}
                          >
                            {busyId === list.id ? 'Saving...' : 'Save & refresh'}
                          </NeoButton>
                          <NeoButton type="submit" size="sm" variant="outlined" disabled={busyId !== null}>
                            Save only
                          </NeoButton>
                          <NeoButton
                            size="sm"
                            variant="text"
                            disabled={busyId !== null}
                            onClick={() => setEditingId(null)}
                          >
                            Cancel
                          </NeoButton>
                        </div>
                      </form>
                    ) : (
                      <div className="flex items-start justify-between gap-3">
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <h3 className="truncate text-[13.5px] font-semibold text-[var(--color-on-surface)]">
                              {list.name}
                            </h3>
                            {statusBadge(list)}
                            <span className="mono-data rounded-[4px] bg-[var(--color-surface)] px-1.5 py-0.5 text-[10.5px] text-[var(--color-on-surface-variant)]">
                              {list.format}
                            </span>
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
                              onClick={() => startEdit(list)}
                              className="inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)] disabled:opacity-50"
                            >
                              <Pencil aria-hidden="true" className="h-3 w-3" />
                              Edit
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
                    )}
                  </li>
                );
              })}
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
                      {busyId === item.sourceUrl ? 'Adding' : 'Add'}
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
