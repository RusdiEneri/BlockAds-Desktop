# BlockAds Desktop: Design System Specification

The shipped desktop UI mirrors the Material 3 dark theme of `blockads-android` (`frontend/src/style.css`) so the desktop and Android apps share one brand identity.

## Design Read and Dials

> Reading this as: Windows desktop DNS ad-blocker and telemetry console for privacy-focused users, in a dark Material 3 instrument style, dial **ENERGY 1 / RHYTHM 2 / MOTION 1**.

- **ENERGY 1 (Calm)**: Flat dark surfaces with one phosphor green accent reserved for protection state and primary actions.
- **RHYTHM 2 (Balanced)**: Primary hero card on Home with the power control, paired with compact stat cards, 24-hour activity chart, and two-column operational panels on subviews.
- **MOTION 1 (Restrained)**: Soft breathing ring on the active power button and hover/active transitions; all continuous motion stops under `prefers-reduced-motion: reduce`.

## Color Palette

Defined in `frontend/src/style.css` (`@theme`):

| Token | Hex | Role |
| :--- | :--- | :--- |
| `--color-bg` | `#0d1117` | Window canvas background |
| `--color-surface` | `#161b22` | Cards and navigation rail |
| `--color-surface-variant` | `#21262d` | Filled surfaces and neutral chips |
| `--color-surface-high` | `#30363d` | Input borders and scrollbars |
| `--color-on-surface` | `#f0f6fc` | Primary text (17.39:1 on `#0d1117`) |
| `--color-on-surface-variant` / `--color-on-surface-tertiary` | `#8b949e` | Secondary labels and hints (4.95:1+ on all card/row/badge surfaces) |
| `--color-primary` | `#39d353` | Protected state and primary button fill (`#071a0e` ink: 9.13:1) |
| `--color-primary-container` | `#163822` | Active chip/tonal button container (`#86efac` text: 9.22:1) |
| `--color-secondary` | `#58a6ff` | Connecting state (`#071a0e` ink: 7.15:1) |
| `--color-amber` / `--color-security` | `#ffc107` / `#ff9800` | Warning/loopback-only and stopping states |
| `--color-danger` / `--color-danger-dim` | `#ff6b6b` / `#da3633` | Unprotected/error states (`#fca5a5` on `#3f1518`: 8.31:1; `#ffffff` on `#da3633`: 4.61:1) |

## Typography

- Font stack: `"Segoe UI Variable Text", "Segoe UI", Roboto, system-ui, sans-serif` (native Windows legibility, zero remote font requests).
- Base body: `14px / 20px`.
- Page `<h1>` (one per view in the header): `20px` semibold.
- Home hero status `<h2>`: `28px` bold.
- Data tables and form inputs: `12px` to `13px`.

## Radii and Elevation

- Cards: `16px` (`rounded-2xl`) with subtle `m3-elev-1` / `m3-elev-2` elevation shadows.
- Controls and inputs: `12px` (`rounded-xl`).
- Primary action buttons, nav selection pills, and the circular power toggle: `999px` (`rounded-full`).
- Status badges (`NeoBadge`): `12px` rounded rectangles without glow.

## Honesty and Accessibility Rules

- Header, sidebar, badges, and diagnostics display **Protected** only when `status.systemDns` is `true`; loopback-only filtering is labeled **Loopback only**.
- Every interactive control uses a native element, shows `cursor: pointer` when enabled and `cursor: not-allowed` when disabled, carries a visible focus ring (`:focus-visible`), and has an accessible name (decorative icons carry `aria-hidden="true"`).
- Every data view provides explicit empty, loading, and error states.
