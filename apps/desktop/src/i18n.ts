import type { Locale } from './types';

export interface Translations {
  searchPlaceholder: string;
  workspaceLabel: string;
  modeFull: string;
  modeSimple: string;
  undo: string;
  redo: string;
  settings: string;
  tutorial: string;
  connected: string;
  disconnected: string;
  tabs: {
    home: string;
    draw: string;
    edit: string;
    model: string;
    annotate: string;
    view: string;
    file: string;
    ai: string;
  };
  panels: {
    create: string;
    modify: string;
    precision: string;
    camera: string;
    document: string;
    unitsPaper: string;
    future3d: string;
    aiPanel: string;
    previewTx: string;
    interface: string;
  };
  tools: {
    select: string;
    line: string;
    polyline: string;
    circle: string;
    arc: string;
    ellipse: string;
    polygon: string;
    spline: string;
    move: string;
    copy: string;
    rotate: string;
    scale: string;
    mirror: string;
    offset: string;
    trim: string;
    extend: string;
    fillet: string;
    chamfer: string;
    delete: string;
    grid: string;
    snap: string;
    osnap: string;
    ortho: string;
    polar: string;
    resetView: string;
    iso: string;
    top: string;
    front: string;
    right: string;
    newDoc: string;
    save: string;
    openDoc: string;
    loadV0: string;
    loadV1: string;
    previewDemo: string;
    acceptPreview: string;
    cancelPreview: string;
    extrude: string;
    sketch3d: string;
    theme: string;
    iconColors: string;
  };
  dockLeftTitle: string;
  dockRightTitle: string;
  entitiesLabel: string;
  noEntities: string;
  auditLog: string;
  noAuditYet: string;
  docInfo: string;
  internalUnitNote: string;
  schemaVersion: string;
  displayUnit: string;
  paperSize: string;
  projection: string;
  originOffset: string;
  isoSni: string;
  ansi: string;
  commandPrompt: string;
  commandHint: string;
  run: string;
  cmdHeader: string;
  aiNoticeTitle: string;
  aiNoticeBody: string;
  aiNoticeSub: string;
  previewBanner: string;
  futureBadge: string;
  futureTooltip: string;
  dialogThemeTitle: string;
  themePreset: string;
  themeLight: string;
  themeDark: string;
  themeCustom: string;
  colorRibbon: string;
  colorCanvas: string;
  colorGrid: string;
  colorGridMinor: string;
  colorGridMajor: string;
  colorAxisX: string;
  colorAxisY: string;
  colorAxisZ: string;
  colorPanel: string;
  colorText: string;
  colorHighlight: string;
  exportTheme: string;
  importTheme: string;
  enableIconColors: string;
  languageLabel: string;
  shortcutsTitle: string;
  resetDefaults: string;
  close: string;
  tutorialTitle: string;
  tutorialSteps: Array<{ title: string; body: string }>;
  next: string;
  prev: string;
  done: string;
  msgLineHint: string;
  msgCircleHint: string;
  msgDeleteHint: string;
  msgSelectHint: string;
  msgSaved: string;
  msgLoaded: string;
  msgMigrated: string;
  msgUnknownCmd: string;
  msgPreviewStarted: string;
  msgPreviewAccepted: string;
  msgPreviewCancelled: string;
  msgUndone: string;
  msgRedone: string;
}

export const I18N: Record<Locale, Translations> = {
  id: {
    searchPlaceholder: 'Cari perintah… (Ctrl+K)',
    workspaceLabel: 'Ruang Kerja',
    modeFull: 'Lengkap (3D)',
    modeSimple: 'Sederhana (2D)',
    undo: 'Urungkan',
    redo: 'Ulangi',
    settings: 'Tema & Pengaturan',
    tutorial: 'Panduan',
    connected: 'Inti Rust aktif',
    disconnected: 'Server inti terputus',
    tabs: {
      home: 'Beranda',
      draw: 'Gambar',
      edit: 'Ubah',
      model: 'Model 3D',
      annotate: 'Anotasi',
      view: 'Tampilan',
      file: 'Berkas',
      ai: 'AI',
    },
    panels: {
      create: 'Buat Geometri',
      modify: 'Modifikasi',
      precision: 'Presisi & Grid',
      camera: 'Sudut Pandang',
      document: 'Berkas .drf',
      unitsPaper: 'Satuan & Kertas',
      future3d: 'Kernel 3D (Tahap 3)',
      aiPanel: 'Asisten Opsional',
      previewTx: 'Pratinjau Transaksi',
      interface: 'Antarmuka',
    },
    tools: {
      select: 'Pilih / Geser',
      line: 'Garis',
      polyline: 'Polyline',
      circle: 'Lingkaran',
      arc: 'Busur',
      ellipse: 'Elips',
      polygon: 'Poligon',
      spline: 'Spline',
      move: 'Geser',
      copy: 'Salin',
      rotate: 'Putar',
      scale: 'Skala',
      mirror: 'Cermin',
      offset: 'Offset',
      trim: 'Trim',
      extend: 'Extend',
      fillet: 'Fillet',
      chamfer: 'Chamfer',
      delete: 'Hapus',
      grid: 'Grid',
      snap: 'Snap Grid',
      osnap: 'OSNAP',
      ortho: 'Ortho',
      polar: 'Polar',
      resetView: 'Pas Layar',
      iso: 'Isometrik',
      top: 'Atas',
      front: 'Depan',
      right: 'Kanan',
      newDoc: 'Baru',
      save: 'Simpan .drf',
      openDoc: 'Buka .drf',
      loadV0: 'Uji Migrasi v0',
      loadV1: 'Buka Fixture v1',
      previewDemo: 'Uji Pratinjau',
      acceptPreview: 'Terima',
      cancelPreview: 'Batal',
      extrude: 'Ekstrusi',
      sketch3d: 'Sketsa 3D',
      theme: 'Tema',
      iconColors: 'Warna Ikon',
    },
    dockLeftTitle: 'Struktur & Objek',
    dockRightTitle: 'Properti & Command Bus',
    entitiesLabel: 'Entitas',
    noEntities: 'Belum ada objek. Pilih Garis atau Lingkaran lalu klik di kanvas.',
    auditLog: 'Log Transaksi Command Bus',
    noAuditYet: 'Belum ada perintah dieksekusi.',
    docInfo: 'Info Dokumen',
    internalUnitNote: 'Geometri internal selalu f64 (mm)',
    schemaVersion: 'Versi Skema',
    displayUnit: 'Satuan Tampilan',
    paperSize: 'Ukuran Kertas',
    projection: 'Proyeksi',
    originOffset: 'Floating Origin (mm)',
    isoSni: 'Sudut 1 (ISO/SNI)',
    ansi: 'Sudut 3 (ANSI)',
    commandPrompt: 'Perintah:',
    commandHint: 'Contoh: line 0,0 120,60  |  circle 60,30 20  |  undo  |  unit cm  |  theme dark',
    run: 'Kirim',
    cmdHeader: 'Jalur Perintah (Command Bus)',
    aiNoticeTitle: 'Hubungkan AI untuk memakai fitur ini',
    aiNoticeBody:
      'Seluruh fungsi CAD inti Draften berjalan 100% offline tanpa AI. Fitur AI bersifat opsional dan memakai API key Anda sendiri (atau model lokal) yang disimpan di keychain OS mulai Tahap 9.',
    aiNoticeSub: 'Tidak ada API key bawaan • Tidak ada data dikirim tanpa izin eksplisit Anda.',
    previewBanner: 'Mode Pratinjau aktif — perubahan belum disimpan ke riwayat utama.',
    futureBadge: 'Tahap 3',
    futureTooltip: 'Dijadwalkan pada Tahap 3 (kernel Open CASCADE) — tidak dipalsukan di Tahap 1B.',
    dialogThemeTitle: 'Tema, Warna & Pengaturan Antarmuka',
    themePreset: 'Preset Tema',
    themeLight: 'Terang (Default)',
    themeDark: 'Gelap',
    themeCustom: 'Kustom',
    colorRibbon: 'Ribbon',
    colorCanvas: 'Area Grafik',
    colorGrid: 'Grid',
    colorGridMinor: 'Grid Minor',
    colorGridMajor: 'Grid Major',
    colorAxisX: 'Sumbu X',
    colorAxisY: 'Sumbu Y',
    colorAxisZ: 'Sumbu Z',
    colorPanel: 'Panel & Bingkai',
    colorText: 'Teks',
    colorHighlight: 'Highlight / Aksen',
    exportTheme: 'Ekspor JSON',
    importTheme: 'Impor JSON',
    enableIconColors: 'Aktifkan warna semantik pada ikon utama (maks 5 warna)',
    languageLabel: 'Bahasa / Language',
    shortcutsTitle: 'Shortcut Keyboard (dapat diubah)',
    resetDefaults: 'Kembalikan Default',
    close: 'Tutup',
    tutorialTitle: 'Panduan Cepat Draften (Offline)',
    tutorialSteps: [
      {
        title: '1. Tata Letak & Dua Mode',
        body: 'Gunakan dropdown "Ruang Kerja" di bilah atas untuk berpindah antara mode Sederhana (2D ringan) dan Lengkap (3D & panel inspektor). File proyek tetap sama.',
      },
      {
        title: '2. Gambar Garis & Lingkaran',
        body: 'Klik tool Garis (L) atau Lingkaran (C) di ribbon, lalu klik dua titik di kanvas — atau ketik "line 0,0 100,40" / "circle 50,20 18" di baris perintah bawah. Semua aksi lewat Unified Command Bus.',
      },
      {
        title: '3. Undo, Redo & Pratinjau',
        body: 'Gunakan tombol Urungkan/Ulangi di bilah atas (Ctrl+Z / Ctrl+Y). Coba tombol "Uji Pratinjau" di tab Beranda untuk melihat transaksi aman Terima / Batal.',
      },
      {
        title: '4. Tema Terpisah, Ikon & ViewCube',
        body: 'Klik ViewCube (TOP/FRONT/RIGHT) di kanan atas kanvas untuk mengubah sudut pandang. Buka ikon Pengaturan untuk mengatur warna ribbon, kanvas, grid, panel, teks, dan highlight secara terpisah.',
      },
    ],
    next: 'Lanjut',
    prev: 'Kembali',
    done: 'Selesai',
    msgLineHint: 'Mode Garis aktif: klik titik awal, lalu titik akhir di kanvas.',
    msgCircleHint: 'Mode Lingkaran aktif: klik titik pusat, lalu tentukan jari-jari.',
    msgDeleteHint: 'Mode Hapus aktif: klik objek di kanvas atau di panel kiri untuk menghapus.',
    msgSelectHint: 'Mode Pilih / Geser aktif: seret untuk menggeser kanvas, gulir untuk zoom.',
    msgSaved: 'Dokumen tersimpan secara atomik ke',
    msgLoaded: 'Dokumen dibuka:',
    msgMigrated: 'Dimigrasi otomatis dari skema versi',
    msgUnknownCmd: 'Perintah tidak dikenal. Ketik "bantuan" untuk melihat daftar perintah.',
    msgPreviewStarted: 'Transaksi Pratinjau dimulai. Gambar objek, lalu klik Terima atau Batal.',
    msgPreviewAccepted: 'Pratinjau diterima dan dimasukkan sebagai 1 langkah undo.',
    msgPreviewCancelled: 'Pratinjau dibatalkan. Dokumen utama tidak berubah.',
    msgUndone: 'Diurungkan:',
    msgRedone: 'Diulangi:',
  },
  en: {
    searchPlaceholder: 'Search command… (Ctrl+K)',
    workspaceLabel: 'Workspace',
    modeFull: 'Full (3D)',
    modeSimple: 'Simple (2D)',
    undo: 'Undo',
    redo: 'Redo',
    settings: 'Theme & Settings',
    tutorial: 'Guide',
    connected: 'Rust core online',
    disconnected: 'Core server offline',
    tabs: {
      home: 'Home',
      draw: 'Draw',
      edit: 'Edit',
      model: '3D Model',
      annotate: 'Annotate',
      view: 'View',
      file: 'File',
      ai: 'AI',
    },
    panels: {
      create: 'Create Geometry',
      modify: 'Modify',
      precision: 'Precision & Grid',
      camera: 'View Preset',
      document: '.drf File',
      unitsPaper: 'Units & Sheet',
      future3d: '3D Kernel (Stage 3)',
      aiPanel: 'Optional Assistant',
      previewTx: 'Preview Transaction',
      interface: 'Interface',
    },
    tools: {
      select: 'Select / Pan',
      line: 'Line',
      polyline: 'Polyline',
      circle: 'Circle',
      arc: 'Arc',
      ellipse: 'Ellipse',
      polygon: 'Polygon',
      spline: 'Spline',
      move: 'Move',
      copy: 'Copy',
      rotate: 'Rotate',
      scale: 'Scale',
      mirror: 'Mirror',
      offset: 'Offset',
      trim: 'Trim',
      extend: 'Extend',
      fillet: 'Fillet',
      chamfer: 'Chamfer',
      delete: 'Delete',
      grid: 'Grid',
      snap: 'Grid Snap',
      osnap: 'OSNAP',
      ortho: 'Ortho',
      polar: 'Polar',
      resetView: 'Fit View',
      iso: 'Isometric',
      top: 'Top',
      front: 'Front',
      right: 'Right',
      newDoc: 'New',
      save: 'Save .drf',
      openDoc: 'Open .drf',
      loadV0: 'Test v0 Migrate',
      loadV1: 'Open v1 Fixture',
      previewDemo: 'Start Preview',
      acceptPreview: 'Accept',
      cancelPreview: 'Cancel',
      extrude: 'Extrude',
      sketch3d: '3D Sketch',
      theme: 'Theme',
      iconColors: 'Icon Color',
    },
    dockLeftTitle: 'Outline & Objects',
    dockRightTitle: 'Properties & Command Bus',
    entitiesLabel: 'Entities',
    noEntities: 'No geometry yet. Select Line or Circle and click on the viewport.',
    auditLog: 'Command Bus Transaction Log',
    noAuditYet: 'No commands executed yet.',
    docInfo: 'Document Info',
    internalUnitNote: 'Internal geometry is always f64 (mm)',
    schemaVersion: 'Schema Version',
    displayUnit: 'Display Unit',
    paperSize: 'Paper Size',
    projection: 'Projection',
    originOffset: 'Floating Origin (mm)',
    isoSni: 'First Angle (ISO/SNI)',
    ansi: 'Third Angle (ANSI)',
    commandPrompt: 'Command:',
    commandHint: 'Try: line 0,0 120,60  |  circle 60,30 20  |  undo  |  unit in  |  theme dark',
    run: 'Run',
    cmdHeader: 'Command Line (Command Bus)',
    aiNoticeTitle: 'Hubungkan AI untuk memakai fitur ini',
    aiNoticeBody:
      'All core Draften CAD tools work 100% offline without AI. AI assistance is optional and uses your own API key (or local model) stored in OS keychain starting Stage 9.',
    aiNoticeSub: 'No bundled API keys • No data sent externally without explicit consent.',
    previewBanner: 'Preview mode active — changes are not committed to history yet.',
    futureBadge: 'Stage 3',
    futureTooltip: 'Scheduled for Stage 3 (Open CASCADE kernel) — not mocked in Stage 1B.',
    dialogThemeTitle: 'Theme, Colors & Interface Settings',
    themePreset: 'Theme Preset',
    themeLight: 'Light (Default)',
    themeDark: 'Dark',
    themeCustom: 'Custom',
    colorRibbon: 'Ribbon',
    colorCanvas: 'Graphics Area',
    colorGrid: 'Grid',
    colorGridMinor: 'Grid Minor',
    colorGridMajor: 'Grid Major',
    colorAxisX: 'X Axis',
    colorAxisY: 'Y Axis',
    colorAxisZ: 'Z Axis',
    colorPanel: 'Panels & Frame',
    colorText: 'Text',
    colorHighlight: 'Highlight / Accent',
    exportTheme: 'Export JSON',
    importTheme: 'Import JSON',
    enableIconColors: 'Enable semantic colors on primary icons (max 5 colors)',
    languageLabel: 'Language / Bahasa',
    shortcutsTitle: 'Keyboard Shortcuts (editable)',
    resetDefaults: 'Reset Defaults',
    close: 'Close',
    tutorialTitle: 'Draften Quick Guide (Offline)',
    tutorialSteps: [
      {
        title: '1. Clean Layout & Dual Modes',
        body: 'Switch between Simple (lightweight 2D) and Full (3D & inspector panels) using the Workspace dropdown. Your .drf document stays identical.',
      },
      {
        title: '2. Draw Lines & Circles',
        body: 'Pick Line (L) or Circle (C) from the ribbon and click two points on the canvas — or type "line 0,0 100,40" / "circle 50,20 18" below. Every mutation uses the Unified Command Bus.',
      },
      {
        title: '3. Undo, Redo & Preview',
        body: 'Use Undo/Redo in the top bar (Ctrl+Z / Ctrl+Y). Try "Start Preview" on the Home tab to test isolated Accept / Cancel transactions.',
      },
      {
        title: '4. Separate Theme Tokens & ViewCube',
        body: 'Click the ViewCube (TOP/FRONT/RIGHT) in the top-right to switch camera views. Open Settings to customize ribbon, canvas, grid, panel, text, and highlight colors independently.',
      },
    ],
    next: 'Next',
    prev: 'Back',
    done: 'Done',
    msgLineHint: 'Line active: click start point, then end point.',
    msgCircleHint: 'Circle active: click center point, then drag/click radius.',
    msgDeleteHint: 'Delete active: click an entity on canvas or in the outline list.',
    msgSelectHint: 'Select / Pan active: drag to pan, scroll to zoom.',
    msgSaved: 'Atomically saved document to',
    msgLoaded: 'Opened document:',
    msgMigrated: 'Automatically migrated from schema version',
    msgUnknownCmd: 'Unknown command. Type "help" to view available commands.',
    msgPreviewStarted: 'Preview transaction started. Draw geometry, then click Accept or Cancel.',
    msgPreviewAccepted: 'Preview accepted and committed as 1 undo step.',
    msgPreviewCancelled: 'Preview cancelled. Committed document is unchanged.',
    msgUndone: 'Undone:',
    msgRedone: 'Redone:',
  },
};
