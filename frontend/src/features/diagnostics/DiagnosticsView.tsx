import { NeoCard } from '../../components/NeoCard';
import { NeoBadge } from '../../components/NeoBadge';
import { NeoButton } from '../../components/NeoButton';
import type { AppInfo, DiagnosticCheck } from '../../lib/types';

interface DiagnosticsViewProps {
  appInfo: AppInfo | null;
  checks: DiagnosticCheck[];
  onRefresh: () => void;
  refreshing: boolean;
}

function toneFor(status: string) {
  if (status === 'PASS') return <NeoBadge tone="active">Pass</NeoBadge>;
  if (status === 'FAIL') return <NeoBadge tone="blocked">Fail</NeoBadge>;
  if (status === 'WARN') return <NeoBadge tone="warn">Warn</NeoBadge>;
  return <NeoBadge tone="neutral">Info</NeoBadge>;
}

export function DiagnosticsView({ appInfo, checks, onRefresh, refreshing }: DiagnosticsViewProps) {
  return (
    <div className="flex flex-col gap-4">
      <NeoCard
        title="Diagnostics"
        subtitle="Read only checks. Nothing here changes Windows settings."
        headerAction={
          <NeoButton size="sm" variant="outlined" onClick={onRefresh} disabled={refreshing}>
            {refreshing ? 'Running' : 'Run checks'}
          </NeoButton>
        }
      >
        {checks.length === 0 ? (
          <p className="py-10 text-center text-[13px] text-[#8b949e]">Run the checks to see the current state.</p>
        ) : (
          <ul className="flex flex-col gap-2">
            {checks.map((check) => (
              <li key={`${check.category}-${check.name}`} className="rounded-xl bg-[#1b2028] px-3 py-3">
                <div className="flex flex-wrap items-center gap-2">
                  {toneFor(check.status)}
                  <span className="text-[13px] font-medium text-[#f0f6fc]">{check.name}</span>
                  <NeoBadge tone="neutral">{check.category}</NeoBadge>
                </div>
                <p className="mt-1.5 text-[12px] leading-5 text-[#8b949e]">{check.details}</p>
              </li>
            ))}
          </ul>
        )}
      </NeoCard>

      {appInfo ? (
        <NeoCard title="Build" subtitle="Runtime metadata reported by the engine">
          <dl className="grid grid-cols-1 gap-3 text-[12px] sm:grid-cols-3">
            <div>
              <dt className="text-[#8b949e]">Version</dt>
              <dd className="text-[#f0f6fc]">{appInfo.version}</dd>
            </div>
            <div>
              <dt className="text-[#8b949e]">Engine</dt>
              <dd className="text-[#f0f6fc]">{appInfo.engine}</dd>
            </div>
            <div>
              <dt className="text-[#8b949e]">Platform</dt>
              <dd className="text-[#f0f6fc]">{appInfo.platform}</dd>
            </div>
            <div>
              <dt className="text-[#8b949e]">Elevated</dt>
              <dd className="text-[#f0f6fc]">{appInfo.elevated ? 'Yes' : 'No'}</dd>
            </div>
            <div>
              <dt className="text-[#8b949e]">Profile</dt>
              <dd className="text-[#f0f6fc]">{appInfo.portable ? 'Portable' : 'Installed'}</dd>
            </div>
            <div>
              <dt className="text-[#8b949e]">Data</dt>
              <dd className="break-all text-[#f0f6fc]">{appInfo.dataDir}</dd>
            </div>
          </dl>
        </NeoCard>
      ) : null}
    </div>
  );
}
