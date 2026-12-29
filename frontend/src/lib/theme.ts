export type ThemeMode = 'dark' | 'light' | 'system';
export type AccentId = 'green' | 'blue' | 'teal' | 'amber' | 'rose';

const THEME_KEY = 'blockads.theme';
const ACCENT_KEY = 'blockads.accent';

export const ACCENTS: { id: AccentId; label: string; swatch: string }[] = [
  { id: 'green', label: 'Green', swatch: '#2fd367' },
  { id: 'blue', label: 'Blue', swatch: '#60a5fa' },
  { id: 'teal', label: 'Teal', swatch: '#2dd4bf' },
  { id: 'amber', label: 'Amber', swatch: '#fbbf24' },
  { id: 'rose', label: 'Rose', swatch: '#fb7185' },
];

export function loadThemeMode(): ThemeMode {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === 'dark' || saved === 'light' || saved === 'system') return saved;
  } catch {
    // ignore storage errors
  }
  return 'dark';
}

export function loadAccent(): AccentId {
  try {
    const saved = localStorage.getItem(ACCENT_KEY);
    if (
      saved === 'green' ||
      saved === 'blue' ||
      saved === 'teal' ||
      saved === 'amber' ||
      saved === 'rose'
    ) {
      return saved;
    }
  } catch {
    // ignore storage errors
  }
  return 'green';
}

export function resolveTheme(mode: ThemeMode): 'dark' | 'light' {
  if (mode === 'system') {
    return window.matchMedia?.('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  }
  return mode;
}

export function applyTheme(mode: ThemeMode, accent: AccentId) {
  const resolved = resolveTheme(mode);
  const root = document.documentElement;
  root.dataset.theme = resolved;
  root.dataset.accent = accent;
  root.style.colorScheme = resolved;
  try {
    localStorage.setItem(THEME_KEY, mode);
    localStorage.setItem(ACCENT_KEY, accent);
  } catch {
    // ignore storage errors
  }
}
