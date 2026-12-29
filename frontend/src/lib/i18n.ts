export type Locale = 'en' | 'id';

const LOCALE_KEY = 'blockads.locale';

export function loadLocale(): Locale {
  try {
    const saved = localStorage.getItem(LOCALE_KEY);
    if (saved === 'en' || saved === 'id') return saved;
  } catch {
    // ignore storage errors
  }
  return 'en';
}

export function saveLocale(locale: Locale) {
  try {
    localStorage.setItem(LOCALE_KEY, locale);
  } catch {
    // ignore storage errors
  }
}

const MESSAGES = {
  en: {
    navHome: 'Home',
    navLogs: 'Logs',
    navFilters: 'Filters',
    navRules: 'Rules',
    navFirewall: 'Firewall',
    navStats: 'Stats',
    navSettings: 'Settings',
    titleDashboard: 'Home',
    titleLogs: 'Query log',
    titleFilters: 'Filter lists',
    titleRules: 'Domain rules',
    titleFirewall: 'App firewall (WFP)',
    titleStats: 'Statistics & Diagnostics',
    titleSettings: 'Settings',
    badgeProtected: 'Protected',
    badgeLoopback: 'Loopback only',
    badgeUnprotected: 'Unprotected',
    subProtected: 'System DNS routed through BlockAds',
    subLoopback: 'Listening on loopback only. Windows keeps its own DNS.',
    subUnprotected: 'Protection is off. Windows keeps its own DNS.',
    totalQueries: 'Total Queries',
    blocked: 'Blocked',
    blockRate: 'Block Rate',
    filterRules: 'Filter Rules',
    recentBlocked: 'Recent blocked',
    viewAll: 'View all',
    testDomain: 'Test a domain',
    check: 'Check',
    clearLog: 'Clear log',
    exportCsv: 'Export CSV',
    exportJson: 'Export JSON',
    blockAction: 'Block',
    allowAction: 'Allow',
    allTime: 'All time',
    searchDomain: 'Search domain',
    recordType: 'Record type',
    timeRange: 'Time range',
    tabAll: 'All',
    tabStarred: 'Starred',
    scheduleTitle: 'Auto-update schedule',
    scheduleSubtitle: 'Background refresh runs only while the DNS listener is active',
    scheduleOff: 'Off',
    appearance: 'Appearance',
    themeLabel: 'Theme',
    themeDark: 'Dark',
    themeLight: 'Light',
    themeSystem: 'System',
    accentLabel: 'Accent color',
    languageLabel: 'Language',
    backupTitle: 'Backup & restore',
    backupSubtitle: 'Export or import custom rules, rewrites, and HTTPS filter subscriptions',
    exportBackup: 'Export backup',
    importBackup: 'Import backup',
    leakCheck: 'Check DNS leak',
    runDiagnostics: 'Run DNS diagnostics',
    nextUpdate: 'Next refresh',
  },
  id: {
    navHome: 'Beranda',
    navLogs: 'Log',
    navFilters: 'Filter',
    navRules: 'Aturan',
    navFirewall: 'Firewall',
    navStats: 'Statistik',
    navSettings: 'Setelan',
    titleDashboard: 'Beranda',
    titleLogs: 'Log kueri',
    titleFilters: 'Daftar filter',
    titleRules: 'Aturan domain',
    titleFirewall: 'Firewall aplikasi (WFP)',
    titleStats: 'Statistik & Diagnostik',
    titleSettings: 'Setelan',
    badgeProtected: 'Terlindungi',
    badgeLoopback: 'Hanya loopback',
    badgeUnprotected: 'Tidak aktif',
    subProtected: 'DNS sistem dirutekan melalui BlockAds',
    subLoopback: 'Hanya mendengarkan di loopback. Windows tetap memakai DNS sendiri.',
    subUnprotected: 'Proteksi mati. Windows tetap memakai DNS sendiri.',
    totalQueries: 'Total Kueri',
    blocked: 'Diblokir',
    blockRate: 'Rasio Blokir',
    filterRules: 'Aturan Filter',
    recentBlocked: 'Baru diblokir',
    viewAll: 'Lihat semua',
    testDomain: 'Uji domain',
    check: 'Periksa',
    clearLog: 'Hapus log',
    exportCsv: 'Ekspor CSV',
    exportJson: 'Ekspor JSON',
    blockAction: 'Blokir',
    allowAction: 'Izinkan',
    allTime: 'Semua waktu',
    searchDomain: 'Cari domain',
    recordType: 'Tipe record',
    timeRange: 'Rentang waktu',
    tabAll: 'Semua',
    tabStarred: 'Berbintang',
    scheduleTitle: 'Jadwal pembaruan otomatis',
    scheduleSubtitle: 'Pembaruan latar berjalan saat listener DNS aktif',
    scheduleOff: 'Mati',
    appearance: 'Tampilan',
    themeLabel: 'Tema',
    themeDark: 'Gelap',
    themeLight: 'Terang',
    themeSystem: 'Sistem',
    accentLabel: 'Warna aksen',
    languageLabel: 'Bahasa',
    backupTitle: 'Cadangan & pulihkan',
    backupSubtitle: 'Ekspor atau impor aturan kustom, rewrite, dan langganan filter HTTPS',
    exportBackup: 'Ekspor cadangan',
    importBackup: 'Impor cadangan',
    leakCheck: 'Cek kebocoran DNS',
    runDiagnostics: 'Jalankan diagnostik DNS',
    nextUpdate: 'Pembaruan berikutnya',
  },
} as const;

export type Dict = { [K in keyof (typeof MESSAGES)['en']]: string };

export function getDict(locale: Locale): Dict {
  return MESSAGES[locale];
}
