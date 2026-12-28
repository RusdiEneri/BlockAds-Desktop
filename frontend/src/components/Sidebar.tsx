import React from 'react';
import {
  Activity,
  BarChart3,
  Crown,
  Gauge,
  LayoutDashboard,
  Settings,
  Shield,
} from 'lucide-react';

export type NavTab = 'dashboard' | 'querylog' | 'filters' | 'rules' | 'settings' | 'diagnostics';

interface SidebarProps {
  currentTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  appVersion: string;
  isProtected: boolean;
}

/*
  Desktop counterpart of BlockAdsNavigationRail. Same destinations the desktop
  build actually ships, same selected-indicator treatment (12% primary pill
  behind the icon), same label size.
*/
const NAV_ITEMS: { id: NavTab; label: string; icon: typeof LayoutDashboard }[] = [
  { id: 'dashboard', label: 'Home', icon: LayoutDashboard },
  { id: 'querylog', label: 'Logs', icon: Activity },
  { id: 'filters', label: 'Filters', icon: Shield },
  { id: 'rules', label: 'Rules', icon: Crown },
  { id: 'diagnostics', label: 'Stats', icon: BarChart3 },
  { id: 'settings', label: 'Settings', icon: Settings },
];

export const Sidebar: React.FC<SidebarProps> = ({ currentTab, onSelectTab, appVersion, isProtected }) => {
  return (
    <aside className="flex h-screen w-[88px] shrink-0 flex-col items-center border-r border-[#21262d] bg-[#161b22] py-3 select-none">
      <div className="mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-[#163822]">
        <Gauge aria-hidden="true" className={`h-6 w-6 ${isProtected ? 'text-[#39d353]' : 'text-[#8b949e]'}`} />
      </div>

      <nav aria-label="Primary" className="flex w-full flex-1 flex-col items-center gap-1">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = currentTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelectTab(item.id)}
              aria-current={active ? 'page' : undefined}
              className="group flex w-full flex-col items-center gap-1 rounded-lg py-1.5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#39d353]"
            >
              <span
                className={`flex h-8 w-12 items-center justify-center rounded-full transition-colors ${
                  active ? 'bg-[rgba(57,211,83,0.12)]' : 'group-hover:bg-[#21262d]'
                }`}
              >
                <Icon
                  aria-hidden="true"
                  className={`h-5 w-5 ${active ? 'text-[#39d353]' : 'text-[#8b949e] group-hover:text-[#f0f6fc]'}`}
                />
              </span>
              <span
                className={`text-[10.5px] leading-3 tracking-[-0.2px] ${
                  active ? 'font-semibold text-[#39d353]' : 'text-[#8b949e]'
                }`}
              >
                {item.label}
              </span>
            </button>
          );
        })}
      </nav>

      <div className="px-2 text-center text-[10px] leading-3 text-[#8b949e]">{appVersion}</div>
    </aside>
  );
};
