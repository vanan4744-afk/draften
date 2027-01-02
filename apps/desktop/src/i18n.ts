import type { Locale } from './types';

export interface Translations {
  searchPlaceholder: string;
  workspaceLabel: string;
  wsDefault3d: string;
  wsDefault2d: string;
  wsClassic2d: string;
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
    layers_blocks: string;
    inspect_clean: string;
    paper_plot: string;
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
    construction: string;
    cleanTools: string;
    quickTools: string;
  };
  tools: {
    select: string;
    line: string;
    polyline: string;
    rect: string;
    circle: string;
    arc: string;
    ellipse: string;
    polygon: string;
    spline: string;
    xline: string;
    ray: string;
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
    measure: string;
    match_prop: string;
    cleanDrawing: string;
    paramBlock: string;
    quickTools: string;
    delete: string;
    grid: string;
    snap: string;
    osnap: string;
    ortho: string;
    polar: string;
    dyn: string;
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
    wsDefault3d: 'Default (3D Parametrik Pro)',
    wsDefault2d: 'Default — Fokus 2D',
    wsClassic2d: 'Klasik 2D',
    modeFull: 'Default (3D Parametrik Pro)',
    modeSimple: 'Sederhana (2D Ringan)',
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
      layers_blocks: 'Layer & Blok',
      inspect_clean: 'Ukur & Pembersih',
      paper_plot: 'Ruang Kertas & Cetak',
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
      construction: 'Panduan Konstruksi',
      cleanTools: 'Pembersih Gambar',
      quickTools: 'Alat Cepat',
    },
    tools: {
      select: 'Pilih / Geser',
      line: 'Garis',
      polyline: 'Polyline',
      rect: 'Persegi',
      circle: 'Lingkaran',
      arc: 'Busur',
      ellipse: 'Elips',
      polygon: 'Poligon',
      spline: 'Spline',
      xline: 'Garis Konstruksi',
      ray: 'Ray',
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
      measure: 'Ukur',
      match_prop: 'Salin Gaya',
      cleanDrawing: 'Pembersih Gambar',
      paramBlock: 'Blok Berparameter',
      quickTools: 'Alat Cepat',
      delete: 'Hapus',
      grid: 'Grid',
      snap: 'Snap Grid',
      osnap: 'OSNAP',
      ortho: 'Ortho',
      polar: 'Polar',
      dyn: 'DYN',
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
    dockLeftTitle: 'Navigator Part & Struktur',
    dockRightTitle: 'Properti & Command Bus',
    entitiesLabel: 'Entitas',
    noEntities: 'Belum ada objek 2D. Ketik L / REC / C lalu Space, atau klik ikon di ribbon.',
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
    commandHint:
      'Ketik di kanvas (L, PL, REC, C, XL, RAY, M, CO, TR, DI + Space) atau perintah: line 0,0 120,60 | clean | undo',
    run: 'Kirim',
    cmdHeader: 'Jalur Perintah (Command Bus)',
    aiNoticeTitle: 'Hubungkan AI untuk memakai fitur ini',
    aiNoticeBody:
      'Seluruh fungsi CAD inti Draften berjalan 100% offline tanpa AI. Fitur AI bersifat opsional dan memakai API key Anda sendiri (atau model lokal) yang disimpan di keychain OS mulai Tahap 9.',
    aiNoticeSub: 'Tidak ada API key bawaan • Tidak ada data dikirim tanpa izin eksplisit Anda.',
    previewBanner: 'Mode Pratinjau aktif — perubahan belum disimpan ke riwayat utama.',
    futureBadge: 'Tahap 3C-2',
    futureTooltip: 'Dijadwalkan pada tahap berikutnya sesuai FEATURE_MATRIX.md — tanpa tombol palsu.',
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
        title: '1. Tiga Profil Ruang Kerja pada File .drf yang Sama',
        body: 'Gunakan pemilih "Ruang Kerja" di bilah atas untuk berpindah antara Default (3D Parametrik Pro), Default — Fokus 2D, dan Klasik 2D (kanvas #212830). Seluruh geometri 2D & pohon fitur 3D tetap utuh.',
      },
      {
        title: '2. Ketik Langsung, Dynamic Input & Seleksi 2 Arah',
        body: 'Ketik alias perintah langsung di kanvas (L, PL, REC, C, XL, RAY, M, CO, TR, DI) + Space/Enter. Tekan Tab untuk berpindah kolom Panjang/Sudut pada Dynamic Input, atau seret kiri→kanan (Window biru) / kanan→kiri (Crossing hijau).',
      },
      {
        title: '3. Pohon Fitur DAG, Rollback & Suppress',
        body: 'Di Mode Default 3D, klik fitur pada Navigator untuk menyorot Induk/Turunan, tekan tombol Suppress untuk menonaktifkan fitur sementara, atau geser Rollback Bar untuk menelusuri riwayat pembentukan solid.',
      },
      {
        title: '4. Tema Terpisah, ViewCube & Floating Context Toolbar',
        body: 'Klik muka solid 3D untuk memunculkan Floating Context Toolbar (Sketsa di Muka, Ekstrusi, Potong, Fillet/Chamfer, Ukur), atau klik ViewCube untuk animasi kamera mulus.',
      },
    ],
    next: 'Lanjut',
    prev: 'Kembali',
    done: 'Selesai',
    msgLineHint: 'Garis (L): klik titik awal → arahkan (Tab untuk Dynamic Input Panjang/Sudut) → klik titik akhir.',
    msgCircleHint: 'Lingkaran (C): klik titik pusat → tentukan jari-jari (atau Tab untuk input presisi).',
    msgDeleteHint: 'Hapus: klik objek di kanvas atau tekan Delete pada seleksi kotak.',
    msgSelectHint: 'Pilih: klik objek, seret kiri→kanan (Window biru) atau kanan→kiri (Crossing hijau), gulir 0.001×–10.000×.',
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
    wsDefault3d: 'Default (3D Parametric Pro)',
    wsDefault2d: 'Default — 2D Focus',
    wsClassic2d: 'Classic 2D',
    modeFull: 'Default (3D Parametric Pro)',
    modeSimple: 'Simple (Lightweight 2D)',
    undo: 'Undo',
    redo: 'Redo',
    settings: 'Theme & Settings',
    tutorial: 'Guide',
    connected: 'Rust core online',
    disconnected: 'Core server offline',
    tabs: {
      home: 'Home',
      draw: 'Draw',
      edit: 'Modify',
      model: '3D Model',
      annotate: 'Annotate',
      layers_blocks: 'Layers & Blocks',
      inspect_clean: 'Measure & Clean',
      paper_plot: 'Paper & Plot',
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
      construction: 'Construction Guides',
      cleanTools: 'Clean Drawing',
      quickTools: 'Quick Tools',
    },
    tools: {
      select: 'Select / Pan',
      line: 'Line',
      polyline: 'Polyline',
      rect: 'Rectangle',
      circle: 'Circle',
      arc: 'Arc',
      ellipse: 'Ellipse',
      polygon: 'Polygon',
      spline: 'Spline',
      xline: 'Construction Line',
      ray: 'Ray',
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
      measure: 'Measure',
      match_prop: 'Match Style',
      cleanDrawing: 'Clean Drawing',
      paramBlock: 'Parametric Block',
      quickTools: 'Quick Tools',
      delete: 'Delete',
      grid: 'Grid',
      snap: 'Grid Snap',
      osnap: 'OSNAP',
      ortho: 'Ortho',
      polar: 'Polar',
      dyn: 'DYN',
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
    dockLeftTitle: 'Part Navigator & Structure',
    dockRightTitle: 'Properties & Command Bus',
    entitiesLabel: 'Entities',
    noEntities: 'No 2D geometry yet. Type L / REC / C + Space, or pick a tool from the ribbon.',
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
    commandHint:
      'Type on canvas (L, PL, REC, C, XL, RAY, M, CO, TR, DI + Space) or run: line 0,0 120,60 | clean | undo',
    run: 'Run',
    cmdHeader: 'Command Line (Command Bus)',
    aiNoticeTitle: 'Hubungkan AI untuk memakai fitur ini',
    aiNoticeBody:
      'All core Draften CAD tools work 100% offline without AI. AI assistance is optional and uses your own API key (or local model) stored in OS keychain starting Stage 9.',
    aiNoticeSub: 'No bundled API keys • No data sent externally without explicit consent.',
    previewBanner: 'Preview mode active — changes are not committed to history yet.',
    futureBadge: 'Stage 3C-2',
    futureTooltip: 'Scheduled for upcoming stage per FEATURE_MATRIX.md — zero fake buttons.',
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
        title: '1. Three Workspace Profiles Sharing One .drf Document',
        body: 'Use the Workspace selector in the top bar to switch between Default (3D Parametric Pro), Default — 2D Focus, and Classic 2D (#212830 canvas). All 2D entities and 3D DAG features remain intact.',
      },
      {
        title: '2. Direct Canvas Typing, Dynamic Input & 2-Way Box Selection',
        body: 'Type command aliases directly on the canvas (L, PL, REC, C, XL, RAY, M, CO, TR, DI) + Space/Enter. Press Tab to switch Length/Angle in Dynamic Input, or drag left→right (Window) / right→left (Crossing).',
      },
      {
        title: '3. DAG Feature Tree, Rollback & Suppress',
        body: 'In Default 3D mode, select a feature to highlight Parents/Children, toggle Suppress, or drag the Rollback Bar to step through feature history.',
      },
      {
        title: '4. Separate Theme Tokens, ViewCube & Floating Context Toolbar',
        body: 'Click any 3D solid face to open the Floating Context Toolbar (Sketch on Face, Extrude, Cut, Fillet/Chamfer, Measure), or click the ViewCube for smooth 250 ms camera transitions.',
      },
    ],
    next: 'Next',
    prev: 'Back',
    done: 'Done',
    msgLineHint: 'Line (L): click start point → aim (Tab for Length/Angle Dynamic Input) → click end point.',
    msgCircleHint: 'Circle (C): click center point → set radius (or press Tab for numeric input).',
    msgDeleteHint: 'Delete: click an entity on canvas or press Delete on box selection.',
    msgSelectHint: 'Select: click entity, drag left→right (Window) or right→left (Crossing), scroll 0.001×–10,000×.',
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
