import React, { useState } from 'react';
import {
  Activity,
  BarChart3,
  LayoutDashboard,
  ListChecks,
  PanelLeftClose,
  PanelLeftOpen,
  Settings,
  Shield,
  ShieldBan,
} from 'lucide-react';
import { BrandLogo } from './BrandLogo';
import type { Dict } from '../lib/i18n';

export type NavTab =
  | 'dashboard'
  | 'querylog'
  | 'filters'
  | 'rules'
  | 'firewall'
  | 'settings'
  | 'diagnostics';

interface SidebarProps {
  currentTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  appVersion: string;
  isProtected: boolean;
  listenAddr?: string;
  breakerOpen?: boolean;
  dict: Dict;
}

export const Sidebar: React.FC<SidebarProps> = ({
  currentTab,
  onSelectTab,
  appVersion,
  isProtected,
  listenAddr,
  breakerOpen = false,
  dict,
}) => {
  const [collapsed, setCollapsed] = useState(false);

  const groups: {
    label: string;
    items: { id: NavTab; label: string; icon: typeof LayoutDashboard }[];
  }[] = [
    {
      label: 'Monitor',
      items: [
        { id: 'dashboard', label: dict.navHome, icon: LayoutDashboard },
        { id: 'querylog', label: dict.navLogs, icon: Activity },
        { id: 'diagnostics', label: dict.navStats, icon: BarChart3 },
      ],
    },
    {
      label: 'Control',
      items: [
        { id: 'filters', label: dict.navFilters, icon: Shield },
        { id: 'rules', label: dict.navRules, icon: ListChecks },
        { id: 'firewall', label: dict.navFirewall, icon: ShieldBan },
        { id: 'settings', label: dict.navSettings, icon: Settings },
      ],
    },
  ];

  const flatItems = groups.flatMap((g) => g.items);

  return (
    <>
      <aside
        className={`hidden h-screen shrink-0 flex-col border-r border-[var(--color-border)] bg-[var(--color-surface)] transition-[width] duration-150 select-none md:flex ${
          collapsed ? 'w-[68px]' : 'w-[224px]'
        }`}
      >
        <div
          className={`flex h-14 items-center border-b border-[var(--color-border)] px-3 ${
            collapsed ? 'justify-center' : 'justify-between gap-2'
          }`}
        >
          <div className={`flex min-w-0 items-center gap-2.5 ${collapsed ? 'justify-center' : ''}`}>
            <BrandLogo className="h-8 w-8 shrink-0" />
            {!collapsed ? (
              <div className="min-w-0">
                <p className="truncate text-[13px] font-semibold leading-4 text-[var(--color-on-surface)]">
                  BlockAds
                </p>
                <p className="mono-data truncate text-[11px] leading-4 text-[var(--color-on-surface-variant)]">
                  Desktop {appVersion}
                </p>
              </div>
            ) : null}
          </div>

          {!collapsed ? (
            <button
              type="button"
              onClick={() => setCollapsed(true)}
              aria-expanded={true}
              aria-label="Collapse sidebar"
              title="Collapse sidebar"
              className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[6px] text-[var(--color-on-surface-variant)] hover:bg-[var(--color-surface-elevated)] hover:text-[var(--color-on-surface)]"
            >
              <PanelLeftClose aria-hidden="true" className="h-4 w-4" />
            </button>
          ) : null}
        </div>

        <nav
          aria-label="Primary"
          className="flex flex-1 flex-col gap-5 overflow-y-auto px-2.5 py-4"
        >
          {groups.map((group) => (
            <div key={group.label} className="flex flex-col gap-1">
              {!collapsed ? (
                <p className="px-2.5 pb-1 text-[11px] font-medium text-[var(--color-on-surface-variant)]">
                  {group.label}
                </p>
              ) : null}
              {group.items.map((item) => {
                const Icon = item.icon;
                const active = currentTab === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => onSelectTab(item.id)}
                    aria-current={active ? 'page' : undefined}
                    aria-label={collapsed ? item.label : undefined}
                    title={collapsed ? item.label : undefined}
                    className={`relative flex h-10 items-center rounded-[8px] transition-colors ${
                      collapsed ? 'justify-center px-0' : 'gap-2.5 px-2.5'
                    } ${
                      active
                        ? 'bg-[var(--color-primary-container)] font-semibold text-[var(--color-on-primary-container)]'
                        : 'text-[var(--color-on-surface-variant)] hover:bg-[var(--color-surface-elevated)] hover:text-[var(--color-on-surface)]'
                    }`}
                  >
                    {active ? (
                      <span
                        aria-hidden="true"
                        className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r bg-[var(--color-primary)]"
                      />
                    ) : null}
                    <Icon aria-hidden="true" className="h-[18px] w-[18px] shrink-0" />
                    {!collapsed ? <span className="truncate text-[13px]">{item.label}</span> : null}
                  </button>
                );
              })}
            </div>
          ))}
        </nav>

        <div className="border-t border-[var(--color-border)] p-2.5">
          {collapsed ? (
            <button
              type="button"
              onClick={() => setCollapsed(false)}
              aria-expanded={false}
              aria-label="Expand sidebar"
              title="Expand sidebar"
              className="flex h-10 w-full items-center justify-center rounded-[8px] text-[var(--color-on-surface-variant)] hover:bg-[var(--color-surface-elevated)] hover:text-[var(--color-on-surface)]"
            >
              <PanelLeftOpen aria-hidden="true" className="h-4 w-4" />
            </button>
          ) : (
            <div className="flex flex-col gap-1.5 rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg)] px-3 py-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--color-on-surface)]">
                  <span
                    aria-hidden="true"
                    className={`h-2 w-2 rounded-full ${
                      isProtected
                        ? 'bg-[var(--color-ok)]'
                        : listenAddr
                          ? 'bg-[var(--color-warn)]'
                          : 'bg-[var(--color-danger)]'
                    }`}
                  />
                  Engine
                </span>
                <span
                  className={`mono-data text-[11px] ${
                    breakerOpen ? 'text-[var(--color-danger)]' : 'text-[var(--color-on-surface-variant)]'
                  }`}
                >
                  {breakerOpen ? 'BREAKER' : 'DoH OK'}
                </span>
              </div>
              <p className="mono-data truncate text-[11px] text-[var(--color-on-surface-variant)]">
                {listenAddr || 'Listener stopped'}
              </p>
            </div>
          )}
        </div>
      </aside>

      <nav
        aria-label="Mobile navigation"
        className="fixed inset-x-0 bottom-0 z-30 flex items-center justify-around border-t border-[var(--color-border)] bg-[var(--color-surface)] px-1 pb-[env(safe-area-inset-bottom)] md:hidden"
      >
        {flatItems.map((item) => {
          const Icon = item.icon;
          const active = currentTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelectTab(item.id)}
              aria-current={active ? 'page' : undefined}
              className={`relative flex h-14 min-w-[48px] flex-1 flex-col items-center justify-center gap-1 px-1 transition-colors ${
                active
                  ? 'font-semibold text-[var(--color-primary)]'
                  : 'text-[var(--color-on-surface-variant)] hover:text-[var(--color-on-surface)]'
              }`}
            >
              {active ? (
                <span
                  aria-hidden="true"
                  className="absolute inset-x-3 top-0 h-[2px] rounded-b bg-[var(--color-primary)]"
                />
              ) : null}
              <Icon aria-hidden="true" className="h-[18px] w-[18px]" />
              <span className="truncate text-[11px] leading-3">{item.label}</span>
            </button>
          );
        })}
      </nav>
    </>
  );
};
