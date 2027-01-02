import './styles.css';
import {
  draftenApi,
  isTauriRuntime,
  listenNativeFileDrop,
  openNativeFileDialog,
  saveNativeFileDialog,
} from './api';
import { I18N } from './i18n';
import { renderIcon } from './icons';
import { applyThemeToDocument, DARK_THEME, LIGHT_THEME, normalizeThemeTokens } from './themes';
import type {
  BooleanKind,
  DisplayUnit,
  DockTab,
  ExtrudeOp,
  FeatureNode,
  HatchPattern,
  LayoutMode,
  LineType,
  Locale,
  PaperSize,
  PickHit,
  PrimitiveSpec,
  ProjectionAngle,
  RevolveAxis,
  RibbonTabId,
  ServerState,
  SketchConstraint2D,
  SketchData,
  SketchPlane,
  SolverDemoResponse,
  ThemeName,
  ThemeTokens,
  ToolId,
  TopoRef,
  UiMode,
  ViewPreset,
} from './types';
import { formatMm } from './types';
import {
  createEmptyPlaneSketch,
  createStarterSketch,
  SketchEditor,
  type SketchToolId,
} from './sketcher';
import { DraftingViewport } from './viewport';
import { Viewport3D } from './webgl3d';

interface ShortcutsConfig {
  line: string;
  circle: string;
  select: string;
  delete: string;
}

const DEFAULT_SHORTCUTS: ShortcutsConfig = {
  line: 'l',
  circle: 'c',
  select: 'v',
  delete: 'd',
};

const STORAGE_THEME_KEY = 'draften.theme.v1';
const STORAGE_SHORTCUTS_KEY = 'draften.shortcuts.v1';
const STORAGE_ICONS_KEY = 'draften.icons.color.v1';
const STORAGE_LOCALE_KEY = 'draften.locale.v1';

class DraftenApp {
  private readonly root: HTMLElement;
  private viewport: DraftingViewport | null = null;
  private viewport3d: Viewport3D | null = null;
  private sketchEditor: SketchEditor | null = null;
  private viewportMode: '2d' | '3d' | 'sketch' = '2d';
  private lastSolverDemo: SolverDemoResponse | null = null;
  private lastPickHit: PickHit | null = null;
  private lastPickMessage = '';
  private state: ServerState | null = null;
  private online = false;

  private locale: Locale = (localStorage.getItem(STORAGE_LOCALE_KEY) as Locale) || 'id';
  private uiMode: UiMode = 'full';
  private activeTab: RibbonTabId = 'home';
  private dockTab: DockTab = 'objects';
  private activeTool: ToolId = 'select';
  private selectedEntityId: string | null = null;
  private showGrid = true;
  private snapEnabled = true;
  private osnapEnabled = true;
  private orthoEnabled = false;
  private polarEnabled = true;
  private snapLabel = '';
  private pendingEntityId: string | null = null;
  private modifyAnchor: { x: number; y: number } | null = null;
  private iconColors = localStorage.getItem(STORAGE_ICONS_KEY) !== 'mono';
  private themeName: ThemeName = 'light';
  private themeTokens: ThemeTokens = { ...LIGHT_THEME };
  private shortcuts: ShortcutsConfig = { ...DEFAULT_SHORTCUTS };
  private commandHistory: string[] = [];
  private searchQuery = '';
  private searchOpen = false;
  private tutorialStep = 0;
  private cursorWorld = { x: 0, y: 0, z: 0 };

  constructor(root: HTMLElement) {
    this.root = root;
    this.loadPreferences();
    applyThemeToDocument(this.themeName, this.themeTokens);
    document.documentElement.dataset.mode = this.uiMode;
    document.documentElement.dataset.icons = this.iconColors ? 'color' : 'mono';
    document.documentElement.lang = this.locale;

    this.buildShell();
    this.bindGlobalKeys();
    this.bindFileDrop();
    void this.bootstrapBackend();
  }

  private t() {
    return I18N[this.locale];
  }

  private loadPreferences(): void {
    try {
      const savedTheme = localStorage.getItem(STORAGE_THEME_KEY);
      if (savedTheme) {
        const parsed = JSON.parse(savedTheme) as { name: ThemeName; tokens: Partial<ThemeTokens> };
        if (parsed?.tokens?.canvas) {
          this.themeName = parsed.name;
          this.themeTokens = normalizeThemeTokens(parsed.tokens, parsed.name === 'dark');
        }
      }
      const savedKeys = localStorage.getItem(STORAGE_SHORTCUTS_KEY);
      if (savedKeys) {
        this.shortcuts = { ...DEFAULT_SHORTCUTS, ...(JSON.parse(savedKeys) as ShortcutsConfig) };
      }
    } catch {
      // Ignore corrupt localStorage preferences cleanly
    }
  }

  private saveThemePreference(): void {
    localStorage.setItem(
      STORAGE_THEME_KEY,
      JSON.stringify({ name: this.themeName, tokens: this.themeTokens }),
    );
  }

  private logMessage(msg: string): void {
    this.commandHistory.unshift(msg);
    if (this.commandHistory.length > 20) this.commandHistory.pop();
    const el = this.root.querySelector('#cmd-history');
    if (el) el.textContent = msg;
  }

  private syncViewportFromState(next: ServerState): void {
    this.viewport?.setScene(next.render_scene);
    this.viewport?.setDisplayUnit(next.document.metadata.display_unit);
    this.viewport?.setPreviewActive(next.preview_active);
    this.viewport?.setLayoutMeta({
      mode: next.document.metadata.layout_mode ?? 'model',
      paperDimsMm: next.paper_dimensions_mm,
      paperSize: next.document.metadata.paper_size,
      title: next.document.metadata.title,
      projection: next.document.metadata.projection_angle,
      layout: next.document.metadata.paper_layout ?? {
        scale_denom: 1,
        viewport_center_mm: { x: 0, y: 0 },
        show_border: true,
        show_title_block: true,
        drawn_by: 'Draften User',
        drawing_no: 'DRF-001',
        revision: 'R0',
      },
    });
  }

  private async bootstrapBackend(): Promise<void> {
    this.online = await draftenApi.health();
    if (this.online) {
      try {
        this.state = await draftenApi.getState();
        this.syncViewportFromState(this.state);
        const startupNotice = await draftenApi.takeStartupNotice();
        if (startupNotice) {
          this.logMessage(startupNotice);
        } else {
          this.logMessage(
            this.locale === 'id'
              ? 'Terhubung ke inti Rust Command Bus (f64, satuan internal mm).'
              : 'Connected to Rust Command Bus core (f64, internal unit mm).',
          );
        }
      } catch (err) {
        this.logMessage(String(err));
      }
    } else {
      this.logMessage(this.t().disconnected);
    }
    this.refreshDynamicUi();
  }

  private applyServerState(next: ServerState): void {
    this.state = next;
    this.online = true;
    this.syncViewportFromState(next);
    this.refreshDynamicUi();
    const hasSolids = Object.keys(next.document.feature_dag?.nodes ?? {}).length > 0;
    if (hasSolids || this.viewportMode === '3d') {
      void this.syncMesh3dBinary();
    }
  }

  private buildShell(): void {
    this.root.innerHTML = `
      <div class="shell">
        <header class="topbar" id="topbar"></header>
        <section class="ribbon" id="ribbon" aria-label="Ribbon"></section>
        <main class="workspace">
          <aside class="side-dock" id="dock-left" aria-label="Outline"></aside>
          <section class="viewport-frame" id="viewport-frame">
            <canvas class="viewport-canvas" id="cad-canvas" aria-label="Drafting viewport"></canvas>
            <canvas class="viewport-canvas" id="cad-canvas-3d" aria-label="3D Shaded viewport" hidden></canvas>
            <canvas class="viewport-canvas" id="cad-canvas-sketch" aria-label="Parametric Sketch viewport" hidden></canvas>
            <div class="vp-mode-hud" id="vp-mode-hud">
              <button type="button" class="vp-mode-chip active" data-vpmode="2d">2D</button>
              <button type="button" class="vp-mode-chip" data-vpmode="3d">3D</button>
              <button type="button" class="vp-mode-chip" data-vpmode="sketch">Sketsa</button>
              <span class="vp-backend-badge" id="vp-backend-badge">Canvas 2D</span>
            </div>
            <div class="vp-pick-toast" id="vp-pick-toast" hidden></div>
            <div class="preview-banner" id="preview-banner" hidden></div>
            <div class="empty-hint" id="empty-hint" hidden></div>
          </section>
          <aside class="side-dock" id="dock-right" aria-label="Properties"></aside>
        </main>
        <footer class="bottom-dock">
          <div class="cmd-box">
            <div class="cmd-history" id="cmd-history"></div>
            <form class="cmd-input-row" id="cmd-form" autocomplete="off">
              <label class="cmd-prompt" for="cmd-input" id="cmd-prompt-label"></label>
              <input class="cmd-input" id="cmd-input" type="text" />
              <button class="cmd-run-btn" type="submit" id="cmd-run-btn"></button>
            </form>
          </div>
          <div class="status-bar" id="status-bar"></div>
        </footer>
      </div>

      <dialog id="settings-dialog" aria-labelledby="settings-title">
        <div class="dlg-header">
          <h1 id="settings-title"></h1>
          <button class="top-icon-btn" id="settings-x" type="button" style="color:var(--dc-text)" aria-label="Close">
            ${renderIcon('close', 'mono', 16)}
          </button>
        </div>
        <div class="dlg-body" id="settings-body"></div>
        <div class="dlg-footer">
          <button class="btn" id="settings-reset" type="button"></button>
          <button class="btn primary" id="settings-close" type="button"></button>
        </div>
      </dialog>

      <dialog id="tutorial-dialog" aria-labelledby="tutorial-title">
        <div class="dlg-header">
          <h1 id="tutorial-title"></h1>
          <button class="top-icon-btn" id="tut-x" type="button" style="color:var(--dc-text)" aria-label="Close">
            ${renderIcon('close', 'mono', 16)}
          </button>
        </div>
        <div class="dlg-body" id="tut-body"></div>
        <div class="dlg-footer">
          <button class="btn" id="tut-prev" type="button"></button>
          <button class="btn primary" id="tut-next" type="button"></button>
        </div>
      </dialog>
    `;

    const canvas = this.root.querySelector<HTMLCanvasElement>('#cad-canvas');
    if (canvas) {
      this.viewport = new DraftingViewport(canvas, this.themeTokens, {
        onCommitLine: (x1, y1, x2, y2) => void this.commitLine(x1, y1, x2, y2, 'ui'),
        onCommitCircle: (cx, cy, r) => void this.commitCircle(cx, cy, r, 'ui'),
        onCommitEntity: (kind, label) => void this.commitEntity(kind, label, 'ui'),
        onModifyClick: (entityId, worldPt) => void this.handleModifyClick(entityId, worldPt),
        onClickEntity: (id) => {
          if (this.activeTool === 'delete' && id) {
            void this.deleteEntity(id);
          } else {
            this.selectedEntityId = id;
            this.refreshDocks();
          }
        },
        onCursorMove: (wx, wy, wz, snapKind) => {
          this.cursorWorld = { x: wx, y: wy, z: wz };
          this.snapLabel = snapKind ? snapKind.toUpperCase() : '';
          this.refreshStatusBar();
        },
        onViewChange: (preset) => {
          this.logMessage(`View → ${preset.toUpperCase()}`);
          this.refreshStatusBar();
        },
      });
    }

    const canvas3d = this.root.querySelector<HTMLCanvasElement>('#cad-canvas-3d');
    if (canvas3d) {
      this.viewport3d = new Viewport3D(canvas3d, this.themeTokens);
      this.bindViewport3dEvents(canvas3d);
      const frame = this.root.querySelector<HTMLElement>('#viewport-frame');
      if (frame) {
        const ro = new ResizeObserver(() => {
          if (this.viewportMode === '3d') {
            const rect = frame.getBoundingClientRect();
            this.viewport3d?.resize(rect.width, rect.height);
          }
        });
        ro.observe(frame);
      }
    }

    const canvasSketch = this.root.querySelector<HTMLCanvasElement>('#cad-canvas-sketch');
    if (canvasSketch) {
      this.sketchEditor = new SketchEditor(canvasSketch, this.themeTokens, {
        onSolveRequest: async (sk: SketchData) => {
          try {
            return await draftenApi.solveSketch(sk);
          } catch (err) {
            this.logMessage(`Sketch solver error: ${String(err)}`);
            return null;
          }
        },
        onChange: () => {
          this.updateViewportHud();
          this.refreshRibbon();
        },
      });
      const frame = this.root.querySelector<HTMLElement>('#viewport-frame');
      if (frame) {
        const ro2 = new ResizeObserver(() => {
          if (this.viewportMode === 'sketch') {
            const rect = frame.getBoundingClientRect();
            this.sketchEditor?.resize(rect.width, rect.height);
          }
        });
        ro2.observe(frame);
      }
    }

    this.root.querySelectorAll<HTMLButtonElement>('[data-vpmode]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const raw = btn.dataset.vpmode;
        const m: '2d' | '3d' | 'sketch' = raw === '3d' ? '3d' : raw === 'sketch' ? 'sketch' : '2d';
        void this.setViewportMode(m);
      });
    });

    this.root.querySelector('#cmd-form')?.addEventListener('submit', (e) => {
      e.preventDefault();
      const input = this.root.querySelector<HTMLInputElement>('#cmd-input');
      if (!input) return;
      const raw = input.value.trim();
      input.value = '';
      if (raw) void this.runCliCommand(raw);
    });

    this.bindDialogHandlers();
    this.refreshDynamicUi();
  }

  private bindDialogHandlers(): void {
    const settingsDlg = this.root.querySelector<HTMLDialogElement>('#settings-dialog');
    const tutDlg = this.root.querySelector<HTMLDialogElement>('#tutorial-dialog');

    this.root.querySelector('#settings-x')?.addEventListener('click', () => settingsDlg?.close());
    this.root.querySelector('#settings-close')?.addEventListener('click', () => settingsDlg?.close());
    this.root.querySelector('#settings-reset')?.addEventListener('click', () => {
      this.themeName = 'light';
      this.themeTokens = { ...LIGHT_THEME };
      this.iconColors = true;
      this.shortcuts = { ...DEFAULT_SHORTCUTS };
      localStorage.removeItem(STORAGE_THEME_KEY);
      localStorage.removeItem(STORAGE_SHORTCUTS_KEY);
      localStorage.setItem(STORAGE_ICONS_KEY, 'color');
      document.documentElement.dataset.icons = 'color';
      applyThemeToDocument(this.themeName, this.themeTokens);
      this.viewport?.setTheme(this.themeTokens);
        this.viewport3d?.setTheme(this.themeTokens);
    this.sketchEditor?.setTheme(this.themeTokens);
      this.renderSettingsBody();
      this.refreshRibbon();
    });
    settingsDlg?.addEventListener('close', () => {
      settingsDlg.returnValue = '';
    });

    this.root.querySelector('#tut-x')?.addEventListener('click', () => tutDlg?.close());
    this.root.querySelector('#tut-prev')?.addEventListener('click', () => {
      this.tutorialStep = Math.max(0, this.tutorialStep - 1);
      this.renderTutorialBody();
    });
    this.root.querySelector('#tut-next')?.addEventListener('click', () => {
      const steps = this.t().tutorialSteps;
      if (this.tutorialStep < steps.length - 1) {
        this.tutorialStep++;
        this.renderTutorialBody();
      } else {
        tutDlg?.close();
      }
    });
    tutDlg?.addEventListener('close', () => {
      tutDlg.returnValue = '';
    });
  }

  private refreshDynamicUi(): void {
    this.refreshTopBar();
    this.refreshRibbon();
    this.refreshDocks();
    this.refreshPreviewAndHint();
    this.refreshCommandBar();
    this.refreshStatusBar();
  }

  private refreshTopBar(): void {
    const t = this.t();
    const topbar = this.root.querySelector('#topbar');
    if (!topbar) return;

    const canUndo = (this.state?.undo_len ?? 0) > 0 && !this.state?.preview_active;
    const canRedo = (this.state?.redo_len ?? 0) > 0 && !this.state?.preview_active;
    const docTitle = this.state?.document.metadata.title ?? 'Draften';

    topbar.innerHTML = `
      <div class="brand-group">
        <span class="brand-mark" aria-hidden="true">D</span>
        <span class="brand-name">Draften</span>
        <span class="conn-dot ${this.online ? '' : 'offline'}" title="${this.online ? t.connected : t.disconnected}"></span>
        <span class="doc-badge">${this.esc(docTitle)}</span>
      </div>
      <div class="center-bar">
        <button class="top-icon-btn" id="btn-undo" type="button" title="${t.undo} (Ctrl+Z)" ${canUndo ? '' : 'disabled'}>
          ${renderIcon('undo', 'mono', 16)}
        </button>
        <button class="top-icon-btn" id="btn-redo" type="button" title="${t.redo} (Ctrl+Y)" ${canRedo ? '' : 'disabled'}>
          ${renderIcon('redo', 'mono', 16)}
        </button>
        <div class="search-wrap">
          ${renderIcon('search', 'mono', 13)}
          <input class="search-input" id="cmd-search" type="search" placeholder="${t.searchPlaceholder}" value="${this.esc(this.searchQuery)}" />
          <div class="search-results" id="search-results" ${this.searchOpen ? '' : 'hidden'}></div>
        </div>
      </div>
      <div class="right-bar">
        <label class="workspace-label" for="mode-select">${t.workspaceLabel}</label>
        <select class="workspace-select" id="mode-select">
          <option value="full" ${this.uiMode === 'full' ? 'selected' : ''}>${t.modeFull}</option>
          <option value="simple" ${this.uiMode === 'simple' ? 'selected' : ''}>${t.modeSimple}</option>
        </select>
        <button class="lang-pill" id="btn-lang" type="button" title="${t.languageLabel}">
          ${this.locale.toUpperCase()}
        </button>
        <button class="top-icon-btn" id="btn-settings" type="button" title="${t.settings}">
          ${renderIcon('palette', 'mono', 16)}
        </button>
        <button class="top-icon-btn" id="btn-tutorial" type="button" title="${t.tutorial}">
          ${renderIcon('help', 'mono', 16)}
        </button>
        <div class="win-controls" aria-hidden="true"><span>−</span><span>□</span><span>×</span></div>
      </div>
    `;

    topbar.querySelector('#btn-undo')?.addEventListener('click', () => void this.doUndo());
    topbar.querySelector('#btn-redo')?.addEventListener('click', () => void this.doRedo());
    topbar.querySelector('#mode-select')?.addEventListener('change', (e) => {
      this.setMode((e.target as HTMLSelectElement).value as UiMode);
    });
    topbar.querySelector('#btn-lang')?.addEventListener('click', () => {
      this.setLocale(this.locale === 'id' ? 'en' : 'id');
    });
    topbar.querySelector('#btn-settings')?.addEventListener('click', () => this.openSettings());
    topbar.querySelector('#btn-tutorial')?.addEventListener('click', () => this.openTutorial());

    const search = topbar.querySelector<HTMLInputElement>('#cmd-search');
    search?.addEventListener('focus', () => {
      this.searchOpen = true;
      this.renderSearchResults();
    });
    search?.addEventListener('input', () => {
      this.searchQuery = search.value;
      this.searchOpen = true;
      this.renderSearchResults();
    });
    search?.addEventListener('blur', () => {
      setTimeout(() => {
        this.searchOpen = false;
        const box = this.root.querySelector<HTMLElement>('#search-results');
        if (box) box.hidden = true;
      }, 150);
    });
    this.renderSearchResults();
  }

  private getSearchableCommands() {
    const t = this.t();
    return [
      { label: t.tools.line, kw: 'line garis l draw', key: this.shortcuts.line.toUpperCase(), run: () => this.setTool('line') },
      { label: t.tools.polyline, kw: 'polyline poli pl draw gambar', key: 'PL', run: () => this.setTool('polyline') },
      { label: t.tools.circle, kw: 'circle lingkaran c draw', key: this.shortcuts.circle.toUpperCase(), run: () => this.setTool('circle') },
      { label: t.tools.arc, kw: 'arc busur a draw gambar', key: 'A', run: () => this.setTool('arc') },
      { label: t.tools.ellipse, kw: 'ellipse elips el draw gambar', key: 'EL', run: () => this.setTool('ellipse') },
      { label: t.tools.polygon, kw: 'polygon poligon pol draw gambar', key: 'POL', run: () => this.setTool('polygon') },
      { label: t.tools.spline, kw: 'spline kurva spl draw gambar', key: 'SPL', run: () => this.setTool('spline') },
      { label: t.tools.move, kw: 'move geser pindah m modify ubah', key: 'M', run: () => this.setTool('move') },
      { label: t.tools.copy, kw: 'copy salin co modify ubah', key: 'CO', run: () => this.setTool('copy') },
      { label: t.tools.rotate, kw: 'rotate putar ro modify ubah', key: 'RO', run: () => this.setTool('rotate') },
      { label: t.tools.scale, kw: 'scale skala sc modify ubah', key: 'SC', run: () => this.setTool('scale') },
      { label: t.tools.mirror, kw: 'mirror cermin mi modify ubah', key: 'MI', run: () => this.setTool('mirror') },
      { label: t.tools.offset, kw: 'offset ofset o modify ubah', key: 'O', run: () => this.setTool('offset') },
      { label: t.tools.trim, kw: 'trim potong tr modify ubah', key: 'TR', run: () => this.setTool('trim') },
      { label: t.tools.extend, kw: 'extend perpanjang ex modify ubah', key: 'EX', run: () => this.setTool('extend') },
      { label: t.tools.fillet, kw: 'fillet sudut lengkung f modify ubah', key: 'F', run: () => this.setTool('fillet') },
      { label: t.tools.chamfer, kw: 'chamfer bevel cha modify ubah', key: 'CHA', run: () => this.setTool('chamfer') },
      { label: t.tools.select, kw: 'select pan pilih geser v', key: this.shortcuts.select.toUpperCase(), run: () => this.setTool('select') },
      { label: t.tools.delete, kw: 'delete hapus erase d', key: this.shortcuts.delete.toUpperCase(), run: () => this.setTool('delete') },
      { label: t.tools.osnap, kw: 'osnap snap objek f3', key: 'F3', run: () => this.toggleOsnap() },
      { label: t.tools.ortho, kw: 'ortho orto tegak lurus f8', key: 'F8', run: () => this.toggleOrtho() },
      { label: t.tools.polar, kw: 'polar sudut tracking f10', key: 'F10', run: () => this.togglePolar() },
      { label: t.undo, kw: 'undo urungkan ctrl+z', key: 'Ctrl+Z', run: () => void this.doUndo() },
      { label: t.redo, kw: 'redo ulangi ctrl+y', key: 'Ctrl+Y', run: () => void this.doRedo() },
      { label: t.tools.iso, kw: 'iso isometric isometrik view', key: 'ISO', run: () => this.setView('iso') },
      { label: t.tools.top, kw: 'top atas plan view', key: 'TOP', run: () => this.setView('top') },
      { label: t.tools.front, kw: 'front depan view', key: 'FRONT', run: () => this.setView('front') },
      { label: t.tools.right, kw: 'right kanan view', key: 'RIGHT', run: () => this.setView('right') },
      { label: `${t.workspaceLabel}: ${t.modeSimple}`, kw: 'simple sederhana 2d mode', key: '2D', run: () => this.setMode('simple') },
      { label: `${t.workspaceLabel}: ${t.modeFull}`, kw: 'full lengkap 3d mode', key: '3D', run: () => this.setMode('full') },
      { label: `${t.tools.theme}: ${t.themeLight}`, kw: 'light terang theme tema', key: '', run: () => this.applyPresetTheme('light') },
      { label: `${t.tools.theme}: ${t.themeDark}`, kw: 'dark gelap theme tema', key: '', run: () => this.applyPresetTheme('dark') },
      { label: t.tools.save, kw: 'save simpan drf', key: '', run: () => void this.saveFile() },
      { label: t.settings, kw: 'settings pengaturan color warna theme tema', key: '', run: () => this.openSettings() },
      { label: t.tutorial, kw: 'tutorial guide panduan help bantuan', key: '?', run: () => this.openTutorial() },
    ];
  }

  private renderSearchResults(): void {
    const box = this.root.querySelector<HTMLElement>('#search-results');
    if (!box) return;
    box.hidden = !this.searchOpen;
    if (!this.searchOpen) return;

    const q = this.searchQuery.trim().toLowerCase();
    const list = this.getSearchableCommands().filter(
      (c) => c.label.toLowerCase().includes(q) || c.kw.includes(q),
    );
    box.innerHTML = list
      .map(
        (item, idx) =>
          `<button type="button" class="search-item" data-idx="${idx}"><span>${this.esc(item.label)}</span>${
            item.key ? `<kbd>${this.esc(item.key)}</kbd>` : ''
          }</button>`,
      )
      .join('');
    box.querySelectorAll<HTMLButtonElement>('.search-item').forEach((btn) => {
      btn.addEventListener('mousedown', (e) => {
        e.preventDefault();
        const cmd = list[Number(btn.dataset.idx)];
        this.searchQuery = '';
        this.searchOpen = false;
        cmd?.run();
        this.refreshTopBar();
      });
    });
  }

  private refreshRibbon(): void {
    const t = this.t();
    const ribbon = this.root.querySelector('#ribbon');
    if (!ribbon) return;

    const visibleTabs: RibbonTabId[] =
      this.uiMode === 'simple'
        ? ['draw', 'edit', 'view', 'ai']
        : ['home', 'draw', 'edit', 'model', 'annotate', 'view', 'file', 'ai'];

    if (!visibleTabs.includes(this.activeTab)) {
      this.activeTab = visibleTabs[0];
    }

    const tabsHtml = visibleTabs
      .map(
        (id) =>
          `<button type="button" class="ribbon-tab ${this.activeTab === id ? 'active' : ''} ${
            id === 'ai' ? 'ai-tab' : ''
          }" data-tab="${id}">${t.tabs[id]}</button>`,
      )
      .join('');

    const bodyHtml = this.buildRibbonBody(this.activeTab);
    ribbon.innerHTML = `
      <div class="ribbon-tabs" role="tablist">${tabsHtml}</div>
      <div class="ribbon-body" id="ribbon-body">${bodyHtml}</div>
    `;

    ribbon.querySelectorAll<HTMLButtonElement>('.ribbon-tab').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.activeTab = btn.dataset.tab as RibbonTabId;
        this.refreshRibbon();
      });
    });

    this.bindRibbonTools(ribbon);
  }

  private buildRibbonBody(tab: RibbonTabId): string {
    const t = this.t();
    const curView = this.viewport?.getViewPreset() ?? 'iso';

    if (tab === 'ai') {
      return `
        <div class="ai-notice">
          ${renderIcon('spark', 'annotate', 24)}
          <div>
            <strong>${t.aiNoticeTitle}</strong>
            <p>${t.aiNoticeBody}</p>
            <p style="margin-top:3px;font-weight:600">${t.aiNoticeSub}</p>
          </div>
        </div>
      `;
    }

    const createPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.activeTool === 'line' ? 'active' : ''}" data-act="tool-line" type="button">
            ${renderIcon('line', 'create')}
            <span>${t.tools.line}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'circle' ? 'active' : ''}" data-act="tool-circle" type="button">
            ${renderIcon('circle', 'create')}
            <span>${t.tools.circle}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'select' ? 'active' : ''}" data-act="tool-select" type="button">
            ${renderIcon('select', 'mono')}
            <span>${t.tools.select}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.create}</div>
      </div>
    `;

    const fullDrawPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.activeTool === 'line' ? 'active' : ''}" data-act="tool-line" type="button">
            ${renderIcon('line', 'create')}
            <span>${t.tools.line}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'polyline' ? 'active' : ''}" data-act="tool-polyline" type="button">
            ${renderIcon('polyline', 'create')}
            <span>${t.tools.polyline}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'circle' ? 'active' : ''}" data-act="tool-circle" type="button">
            ${renderIcon('circle', 'create')}
            <span>${t.tools.circle}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'arc' ? 'active' : ''}" data-act="tool-arc" type="button">
            ${renderIcon('arc', 'mono')}
            <span>${t.tools.arc}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'ellipse' ? 'active' : ''}" data-act="tool-ellipse" type="button">
            ${renderIcon('ellipse', 'mono')}
            <span>${t.tools.ellipse}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'polygon' ? 'active' : ''}" data-act="tool-polygon" type="button">
            ${renderIcon('polygon', 'mono')}
            <span>${t.tools.polygon}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'spline' ? 'active' : ''}" data-act="tool-spline" type="button">
            ${renderIcon('spline', 'mono')}
            <span>${t.tools.spline}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'select' ? 'active' : ''}" data-act="tool-select" type="button">
            ${renderIcon('select', 'mono')}
            <span>${t.tools.select}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.create}</div>
      </div>
    `;

    const modifyPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.activeTool === 'delete' ? 'active' : ''}" data-act="tool-delete" type="button">
            ${renderIcon('delete', 'danger')}
            <span>${t.tools.delete}</span>
          </button>
          <button class="tool-btn" data-act="undo" type="button">
            ${renderIcon('undo', 'mono')}
            <span>${t.undo}</span>
          </button>
          <button class="tool-btn" data-act="redo" type="button">
            ${renderIcon('redo', 'mono')}
            <span>${t.redo}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.modify}</div>
      </div>
    `;

    const fullModifyPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.activeTool === 'move' ? 'active' : ''}" data-act="tool-move" type="button">
            ${renderIcon('move', 'modify')}
            <span>${t.tools.move}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'copy' ? 'active' : ''}" data-act="tool-copy" type="button">
            ${renderIcon('copy', 'mono')}
            <span>${t.tools.copy}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'rotate' ? 'active' : ''}" data-act="tool-rotate" type="button">
            ${renderIcon('rotate', 'mono')}
            <span>${t.tools.rotate}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'scale' ? 'active' : ''}" data-act="tool-scale" type="button">
            ${renderIcon('scale', 'mono')}
            <span>${t.tools.scale}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'mirror' ? 'active' : ''}" data-act="tool-mirror" type="button">
            ${renderIcon('mirror', 'mono')}
            <span>${t.tools.mirror}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'offset' ? 'active' : ''}" data-act="tool-offset" type="button">
            ${renderIcon('offset', 'mono')}
            <span>${t.tools.offset}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'trim' ? 'active' : ''}" data-act="tool-trim" type="button">
            ${renderIcon('trim', 'modify')}
            <span>${t.tools.trim}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'extend' ? 'active' : ''}" data-act="tool-extend" type="button">
            ${renderIcon('extend', 'mono')}
            <span>${t.tools.extend}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'fillet' ? 'active' : ''}" data-act="tool-fillet" type="button">
            ${renderIcon('fillet', 'modify')}
            <span>${t.tools.fillet}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'chamfer' ? 'active' : ''}" data-act="tool-chamfer" type="button">
            ${renderIcon('chamfer', 'mono')}
            <span>${t.tools.chamfer}</span>
          </button>
          <button class="tool-btn ${this.activeTool === 'delete' ? 'active' : ''}" data-act="tool-delete" type="button">
            ${renderIcon('delete', 'danger')}
            <span>${t.tools.delete}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.modify}</div>
      </div>
    `;

    const precisionPanelCompact = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.showGrid ? 'active' : ''}" data-act="toggle-grid" type="button">
            ${renderIcon('grid', 'precision')}
            <span>${t.tools.grid}</span>
          </button>
          <button class="tool-btn ${this.osnapEnabled ? 'active' : ''}" data-act="toggle-osnap" type="button" title="F3">
            ${renderIcon('osnap', 'precision')}
            <span>${t.tools.osnap}</span>
          </button>
          <button class="tool-btn" data-act="fit-view" type="button">
            ${renderIcon('fit', 'mono')}
            <span>${t.tools.resetView}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.precision}</div>
      </div>
    `;

    const precisionPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.showGrid ? 'active' : ''}" data-act="toggle-grid" type="button">
            ${renderIcon('grid', 'precision')}
            <span>${t.tools.grid}</span>
          </button>
          <button class="tool-btn ${this.osnapEnabled ? 'active' : ''}" data-act="toggle-osnap" type="button" title="F3">
            ${renderIcon('osnap', 'precision')}
            <span>${t.tools.osnap}</span>
          </button>
          <button class="tool-btn ${this.orthoEnabled ? 'active' : ''}" data-act="toggle-ortho" type="button" title="F8">
            ${renderIcon('ortho', 'mono')}
            <span>${t.tools.ortho}</span>
          </button>
          <button class="tool-btn ${this.polarEnabled ? 'active' : ''}" data-act="toggle-polar" type="button" title="F10">
            ${renderIcon('polar', 'mono')}
            <span>${t.tools.polar}</span>
          </button>
          <button class="tool-btn ${this.snapEnabled ? 'active' : ''}" data-act="toggle-snap" type="button">
            ${renderIcon('snap', 'mono')}
            <span>${t.tools.snap}</span>
          </button>
          <button class="tool-btn" data-act="fit-view" type="button">
            ${renderIcon('fit', 'mono')}
            <span>${t.tools.resetView}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.precision}</div>
      </div>
    `;

    const viewPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${curView === 'iso' ? 'active' : ''}" data-act="view-iso" type="button">
            ${renderIcon('cube', 'modify')}
            <span>${t.tools.iso}</span>
          </button>
          <button class="tool-btn ${curView === 'top' ? 'active' : ''}" data-act="view-top" type="button">
            ${renderIcon('top', 'mono')}
            <span>${t.tools.top}</span>
          </button>
          <button class="tool-btn ${curView === 'front' ? 'active' : ''}" data-act="view-front" type="button">
            ${renderIcon('front', 'mono')}
            <span>${t.tools.front}</span>
          </button>
          <button class="tool-btn ${curView === 'right' ? 'active' : ''}" data-act="view-right" type="button">
            ${renderIcon('right', 'mono')}
            <span>${t.tools.right}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.camera}</div>
      </div>
    `;

    const previewPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.state?.preview_active ? 'active' : ''}" data-act="preview-start" type="button">
            ${renderIcon('preview', 'annotate')}
            <span>${t.tools.previewDemo}</span>
          </button>
          <button class="tool-btn" data-act="open-theme" type="button">
            ${renderIcon('palette', 'modify')}
            <span>${t.tools.theme}</span>
          </button>
          <button class="tool-btn ${this.iconColors ? 'active' : ''}" data-act="toggle-icons" type="button">
            ${renderIcon('spark', 'mono')}
            <span>${t.tools.iconColors}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.previewTx}</div>
      </div>
    `;

    const docPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn" data-act="new-doc" type="button">
            ${renderIcon('fileNew', 'mono')}
            <span>${t.tools.newDoc}</span>
          </button>
          <button class="tool-btn" data-act="save-doc" type="button">
            ${renderIcon('save', 'precision')}
            <span>${t.tools.save}</span>
          </button>
          <button class="tool-btn" data-act="open-doc" type="button">
            ${renderIcon('open', 'modify')}
            <span>${t.tools.openDoc}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.document}</div>
      </div>
    `;

    switch (tab) {
      case 'home':
        return createPanel + modifyPanel + precisionPanelCompact + viewPanel + previewPanel;
      case 'draw':
        return fullDrawPanel + precisionPanel;
      case 'edit':
        return fullModifyPanel;
      case 'model': {
        const isId = this.locale === 'id';
        if (this.viewportMode === 'sketch' && this.sketchEditor) {
          const sk = this.sketchEditor;
          const pt = sk.sketch.plane.plane_type;
          const planePanel = `
            <div class="ribbon-panel">
              <div class="panel-tools">
                <button class="tool-btn compact ${pt === 'xy' ? 'active' : ''}" data-act="sk-plane-xy" type="button">XY</button>
                <button class="tool-btn compact ${pt === 'xz' ? 'active' : ''}" data-act="sk-plane-xz" type="button">XZ</button>
                <button class="tool-btn compact ${pt === 'yz' ? 'active' : ''}" data-act="sk-plane-yz" type="button">YZ</button>
                <button class="tool-btn compact ${pt === 'planar_face' ? 'active' : ''}" data-act="sk-plane-face" type="button" title="${isId ? 'Gunakan bidang terpilih BVH (TopoRef)' : 'Use picked BVH planar face'}">Face</button>
              </div>
              <div class="panel-label">${isId ? 'Bidang Sketsa' : 'Sketch Plane'}</div>
            </div>
          `;
          const drawPanel = `
            <div class="ribbon-panel">
              <div class="panel-tools">
                <button class="tool-btn compact ${sk.tool === 'select' ? 'active' : ''}" data-act="sk-tool-select" type="button">${isId ? 'Pilih' : 'Sel'}</button>
                <button class="tool-btn compact ${sk.tool === 'line' ? 'active' : ''}" data-act="sk-tool-line" type="button">${isId ? 'Garis' : 'Line'}</button>
                <button class="tool-btn compact ${sk.tool === 'rect' ? 'active' : ''}" data-act="sk-tool-rect" type="button">${isId ? 'Persegi' : 'Rect'}</button>
                <button class="tool-btn compact ${sk.tool === 'circle' ? 'active' : ''}" data-act="sk-tool-circle" type="button">${isId ? 'Lingk.' : 'Cir'}</button>
                <button class="tool-btn compact ${sk.tool === 'arc' ? 'active' : ''}" data-act="sk-tool-arc" type="button">${isId ? 'Busur' : 'Arc'}</button>
              </div>
              <div class="panel-label">${isId ? 'Alat Sketsa' : 'Sketch Draw'}</div>
            </div>
          `;
          const conPanel = `
            <div class="ribbon-panel">
              <div class="panel-tools">
                <button class="tool-btn compact" data-act="sk-con-horizontal" type="button" title="Horizontal">H</button>
                <button class="tool-btn compact" data-act="sk-con-vertical" type="button" title="Vertical">V</button>
                <button class="tool-btn compact" data-act="sk-con-distance" type="button" title="Distance">L</button>
                <button class="tool-btn compact" data-act="sk-con-radius" type="button" title="Radius">R</button>
                <button class="tool-btn compact" data-act="sk-con-parallel" type="button" title="Parallel">∥</button>
                <button class="tool-btn compact" data-act="sk-con-perpendicular" type="button" title="Perpendicular">⊥</button>
                <button class="tool-btn compact" data-act="sk-con-equal_length" type="button" title="Equal Length">=</button>
                <button class="tool-btn compact" data-act="sk-con-tangent" type="button" title="Tangent">TAN</button>
                <button class="tool-btn compact" data-act="sk-con-concentric" type="button" title="Concentric">CON</button>
                <button class="tool-btn compact" data-act="sk-con-angle" type="button" title="Angle 45°">∠</button>
                <button class="tool-btn compact" data-act="sk-con-midpoint" type="button" title="Midpoint">MID</button>
                <button class="tool-btn compact" data-act="sk-conflict-demo" type="button" style="color:#dc2626" title="${isId ? 'Uji konflik dimensi' : 'Test conflicting constraint'}">${isId ? 'Konflik' : 'Err'}</button>
              </div>
              <div class="panel-label">Constraint (f64)</div>
            </div>
          `;
          const actPanel = `
            <div class="ribbon-panel">
              <div class="panel-tools">
                <button class="tool-btn" data-act="sk-save-dag" type="button">
                  ${renderIcon('save', 'create')}
                  <span>${isId ? 'Simpan DAG' : 'Save DAG'}</span>
                </button>
                <button class="tool-btn compact" data-act="sk-reset" type="button">Reset</button>
                <button class="tool-btn compact" data-act="sk-exit" type="button">3D</button>
              </div>
              <div class="panel-label">${isId ? 'Komit' : 'Commit'}</div>
            </div>
          `;
          return planePanel + drawPanel + conPanel + actPanel;
        }
        const parametricPanel = `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn compact" data-act="open-sketch-mode" type="button" title="${isId ? 'Buka mode Sketsa 2D parametrik' : 'Open parametric 2D Sketch mode'}">
                ${renderIcon('sketch3d', 'precision', 18)}
                <span>${isId ? 'Sketsa' : 'Sketch'}</span>
              </button>
              <button class="tool-btn compact" data-act="sketch-top-face" type="button" title="${isId ? 'Buat sketsa di atas muka planar solid terpilih/terakhir (TopoRef)' : 'Sketch on picked/top planar face via TopoRef'}">
                ${renderIcon('faceSketch', 'mono', 18)}
                <span>${isId ? 'Muka' : 'Face'}</span>
              </button>
              <button class="tool-btn compact" data-act="feat-extrude" type="button" title="${isId ? 'Extrude Pad dari profil tertutup sketsa terakhir' : 'Extrude Pad from latest closed sketch loop'}">
                ${renderIcon('extrude', 'create', 18)}
                <span>${isId ? 'Ekstrusi' : 'Extrude'}</span>
              </button>
              <button class="tool-btn compact" data-act="feat-cut" type="button" title="${isId ? 'Extrude Cut (lubang/potong) ke solid aktif' : 'Extrude Cut into active solid'}">
                ${renderIcon('cut3d', 'modify', 18)}
                <span>${isId ? 'Potong' : 'Cut'}</span>
              </button>
              <button class="tool-btn compact" data-act="feat-revolve" type="button" title="${isId ? 'Revolve profil tertutup sketsa mengelilingi sumbu' : 'Revolve closed sketch profile around axis'}">
                ${renderIcon('revolve', 'mono', 18)}
                <span>Revolve</span>
              </button>
              <button class="tool-btn compact ${this.viewportMode === '3d' ? 'active' : ''}" data-act="toggle-vp-3d" type="button" aria-pressed="${this.viewportMode === '3d'}">
                ${renderIcon('cube', 'precision', 18)}
                <span>${this.viewportMode === '3d' ? '2D' : '3D'}</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Parametrik 3D' : '3D Parametric'}</div>
          </div>
        `;
        const booleanEdgePanel = `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn compact" data-act="bool-union" type="button" title="Boolean Union">
                ${renderIcon('boolUnion', 'create', 18)}
                <span>${isId ? 'Gabung' : 'Union'}</span>
              </button>
              <button class="tool-btn compact" data-act="bool-subtract" type="button" title="Boolean Subtract">
                ${renderIcon('boolSubtract', 'mono', 18)}
                <span>${isId ? 'Kurang' : 'Sub'}</span>
              </button>
              <button class="tool-btn compact" data-act="bool-intersect" type="button" title="Boolean Intersect">
                ${renderIcon('boolIntersect', 'mono', 18)}
                <span>${isId ? 'Irisan' : 'Inter'}</span>
              </button>
              <button class="tool-btn compact" data-act="feat-fillet" type="button" title="${isId ? 'Fillet tepi solid aktif (TopoRef)' : 'Fillet active solid edge (TopoRef)'}">
                ${renderIcon('fillet', 'modify', 18)}
                <span>Fillet</span>
              </button>
              <button class="tool-btn compact" data-act="feat-chamfer" type="button" title="${isId ? 'Chamfer tepi solid aktif (TopoRef)' : 'Chamfer active solid edge (TopoRef)'}">
                ${renderIcon('chamfer', 'mono', 18)}
                <span>Chamfer</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Boolean & Tepi' : 'Boolean & Edge'}</div>
          </div>
        `;
        const solidsPanel = `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn compact" data-act="solid-box" type="button">
                ${renderIcon('cube', 'create', 18)}
                <span>${isId ? 'Balok' : 'Box'}</span>
              </button>
              <button class="tool-btn compact" data-act="solid-cylinder" type="button">
                ${renderIcon('circle', 'create', 18)}
                <span>${isId ? 'Sil.' : 'Cyl'}</span>
              </button>
              <button class="tool-btn compact" data-act="solid-sphere" type="button">
                ${renderIcon('ellipse', 'mono', 18)}
                <span>${isId ? 'Bola' : 'Sph'}</span>
              </button>
              <button class="tool-btn compact" data-act="solid-cone" type="button">
                ${renderIcon('polygon', 'mono', 18)}
                <span>${isId ? 'Krc.' : 'Cone'}</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Primitif Solid' : 'Primitives'}</div>
          </div>
        `;
        const solverPanel = `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn compact" data-act="solver-under" type="button" title="Solver UnderConstrained">
                ${renderIcon('line', 'mono', 18)}
                <span>Under</span>
              </button>
              <button class="tool-btn compact" data-act="solver-fully" type="button" title="Solver FullyConstrained">
                ${renderIcon('ortho', 'create', 18)}
                <span>Fully</span>
              </button>
              <button class="tool-btn compact" data-act="solver-over" type="button" title="Solver OverConstrained">
                ${renderIcon('dimLinear', 'annotate', 18)}
                <span>Over</span>
              </button>
              <button class="tool-btn compact" data-act="solver-conflicting" type="button" title="Solver Conflicting">
                ${renderIcon('delete', 'danger', 18)}
                <span>${isId ? 'Konflik' : 'Err'}</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Solver (f64)' : 'Solver (f64)'}</div>
          </div>
        `;
        return parametricPanel + booleanEdgePanel + solidsPanel + solverPanel + viewPanel;
      }
      case 'annotate': {
        const isId = this.locale === 'id';
        const mode = this.state?.document.metadata.layout_mode ?? 'model';
        const curScale = this.state?.document.metadata.paper_layout?.scale_denom ?? 1;
        return `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn" data-act="add-dim-linear" type="button">
                ${renderIcon('dimLinear', 'annotate')}
                <span>${isId ? 'Dim Linear' : 'Linear'}</span>
              </button>
              <button class="tool-btn" data-act="add-dim-radius" type="button">
                ${renderIcon('dimRadius', 'annotate')}
                <span>${isId ? 'Radius (R)' : 'Radius'}</span>
              </button>
              <button class="tool-btn" data-act="add-dim-diam" type="button">
                ${renderIcon('dimRadius', 'mono')}
                <span>${isId ? 'Diameter Ø' : 'Diameter'}</span>
              </button>
              <button class="tool-btn" data-act="add-dim-angular" type="button">
                ${renderIcon('dimAngular', 'mono')}
                <span>${isId ? 'Sudut (°)' : 'Angle'}</span>
              </button>
              <button class="tool-btn" data-act="add-text" type="button">
                ${renderIcon('text', 'mono')}
                <span>${isId ? 'Teks' : 'Text'}</span>
              </button>
              <button class="tool-btn" data-act="add-leader" type="button">
                ${renderIcon('leader', 'mono')}
                <span>Leader</span>
              </button>
              <button class="tool-btn" data-act="add-hatch" type="button">
                ${renderIcon('hatch', 'annotate')}
                <span>Hatch</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Dimensi & Anotasi (ISO/SNI)' : 'Dimensions & Annotations'}</div>
          </div>
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn ${mode === 'model' ? 'active' : ''}" data-act="layout-model" type="button">
                ${renderIcon('grid', 'mono')}
                <span>Model</span>
              </button>
              <button class="tool-btn ${mode === 'paper' ? 'active' : ''}" data-act="layout-paper" type="button">
                ${renderIcon('paperLayout', 'modify')}
                <span>${isId ? 'Kertas' : 'Paper'}</span>
              </button>
              <button class="tool-btn ${curScale === 1 ? 'active' : ''}" data-act="scale-1" type="button">
                ${renderIcon('ruler', 'mono')}
                <span>1:1</span>
              </button>
              <button class="tool-btn ${curScale === 2 ? 'active' : ''}" data-act="scale-2" type="button">
                ${renderIcon('ruler', 'mono')}
                <span>1:2</span>
              </button>
              <button class="tool-btn ${curScale === 5 ? 'active' : ''}" data-act="scale-5" type="button">
                ${renderIcon('ruler', 'mono')}
                <span>1:5</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Layout Kertas A4–A0' : 'Paper Layout A4–A0'}</div>
          </div>
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn" data-act="unit-mm" type="button">${renderIcon('ruler', 'annotate')}<span>mm</span></button>
              <button class="tool-btn" data-act="unit-cm" type="button">${renderIcon('ruler', 'mono')}<span>cm</span></button>
              <button class="tool-btn" data-act="unit-m" type="button">${renderIcon('ruler', 'mono')}<span>m</span></button>
            </div>
            <div class="panel-label">${isId ? 'Satuan' : 'Units'}</div>
          </div>
        `;
      }
      case 'view':
        return viewPanel + precisionPanel + previewPanel;
      case 'file': {
        const isId = this.locale === 'id';
        const io2dPanel = `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn" data-act="export-dxf" type="button">
                ${renderIcon('save', 'create')}
                <span>DXF</span>
              </button>
              <button class="tool-btn" data-act="export-svg" type="button">
                ${renderIcon('save', 'precision')}
                <span>SVG</span>
              </button>
              <button class="tool-btn" data-act="export-pdf" type="button">
                ${renderIcon('paperLayout', 'annotate')}
                <span>PDF</span>
              </button>
              <button class="tool-btn" data-act="import-dxf" type="button">
                ${renderIcon('open', 'mono')}
                <span>${isId ? 'Impor DXF' : 'Import DXF'}</span>
              </button>
              <button class="tool-btn" data-act="import-svg" type="button">
                ${renderIcon('open', 'mono')}
                <span>${isId ? 'Impor SVG' : 'Import SVG'}</span>
              </button>
              <button class="tool-btn" data-act="import-dwg" type="button">
                ${renderIcon('open', 'modify')}
                <span>${isId ? 'Impor DWG' : 'Import DWG'}</span>
              </button>
              <button class="tool-btn" data-act="dwg-status" type="button">
                ${renderIcon('migrate', 'modify')}
                <span>DWG Bridge</span>
              </button>
            </div>
            <div class="panel-label">${isId ? 'Ekspor / Impor 2D Aman' : 'Safe 2D Export / Import'}</div>
          </div>
        `;
        return docPanel + io2dPanel + previewPanel;
      }
      default:
        return createPanel;
    }
  }

  private bindRibbonTools(ribbon: Element): void {
    ribbon.querySelectorAll<HTMLButtonElement>('[data-act]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const act = btn.dataset.act;
        if (!act) return;
        switch (act) {
          case 'tool-line':
          case 'tool-polyline':
          case 'tool-circle':
          case 'tool-arc':
          case 'tool-ellipse':
          case 'tool-polygon':
          case 'tool-spline':
          case 'tool-move':
          case 'tool-copy':
          case 'tool-rotate':
          case 'tool-scale':
          case 'tool-mirror':
          case 'tool-offset':
          case 'tool-trim':
          case 'tool-extend':
          case 'tool-fillet':
          case 'tool-chamfer':
          case 'tool-select':
          case 'tool-delete':
            this.setTool(act.replace('tool-', '') as ToolId);
            break;
          case 'add-dim-linear':
            void this.runCliCommand('dim -40,0 40,0 18');
            break;
          case 'add-dim-radius':
            void this.runCliCommand('dimr 0,0 24 35');
            break;
          case 'add-dim-diam':
            void this.runCliCommand('dimd 0,0 24 -35');
            break;
          case 'add-dim-angular':
            void this.runCliCommand('dima 0,0 40,0 25,30 22');
            break;
          case 'add-text':
            void this.runCliCommand('text 0,-28 5 ISO/SNI');
            break;
          case 'add-leader':
            void this.runCliCommand('leader 20,15 50,35 Chamfer 10x10');
            break;
          case 'add-hatch':
            void this.runCliCommand('hatch rect -35,-20 35,20 diagonal 6');
            break;
          case 'layout-model':
            void this.setLayoutMode('model');
            break;
          case 'layout-paper':
            void this.setLayoutMode('paper');
            break;
          case 'scale-1':
          case 'scale-2':
          case 'scale-5':
            void this.setPaperScale(Number(act.replace('scale-', '')));
            break;
          case 'solid-box':
            void this.addSolid('Box');
            break;
          case 'solid-cylinder':
            void this.addSolid('Cylinder');
            break;
          case 'solid-sphere':
            void this.addSolid('Sphere');
            break;
          case 'solid-cone':
            void this.addSolid('Cone');
            break;
          case 'toggle-vp-3d':
            void this.setViewportMode(this.viewportMode === '3d' ? '2d' : '3d');
            break;
          case 'solver-under':
            void this.runSolverCheck('under');
            break;
          case 'solver-fully':
            void this.runSolverCheck('fully');
            break;
          case 'solver-over':
            void this.runSolverCheck('over');
            break;
          case 'solver-conflicting':
            void this.runSolverCheck('conflicting');
            break;
          case 'open-sketch-mode':
            void this.setViewportMode('sketch');
            break;
          case 'sketch-top-face':
            void this.openFaceSketchMode();
            break;
          case 'feat-extrude':
            void this.addExtrudeFromLatestSketch('pad');
            break;
          case 'feat-cut':
            void this.addExtrudeFromLatestSketch('cut');
            break;
          case 'feat-revolve':
            void this.addRevolveFromLatestSketch();
            break;
          case 'bool-union':
            void this.addBooleanOnLatestSolids('union');
            break;
          case 'bool-subtract':
            void this.addBooleanOnLatestSolids('subtract');
            break;
          case 'bool-intersect':
            void this.addBooleanOnLatestSolids('intersect');
            break;
          case 'feat-fillet':
            void this.addEdgeModifyOnLatestSolid('fillet');
            break;
          case 'feat-chamfer':
            void this.addEdgeModifyOnLatestSolid('chamfer');
            break;
          case 'sk-exit':
            void this.setViewportMode('3d');
            break;
          case 'sk-plane-xy':
            this.sketchEditor?.setPlane({ plane_type: 'xy' });
            break;
          case 'sk-plane-xz':
            this.sketchEditor?.setPlane({ plane_type: 'xz' });
            break;
          case 'sk-plane-yz':
            this.sketchEditor?.setPlane({ plane_type: 'yz' });
            break;
          case 'sk-plane-face':
            this.setSketchPlaneFromPickedFace();
            break;
          case 'sk-tool-select':
          case 'sk-tool-line':
          case 'sk-tool-rect':
          case 'sk-tool-circle':
          case 'sk-tool-arc':
            this.sketchEditor?.setTool(act.replace('sk-tool-', '') as SketchToolId);
            this.refreshRibbon();
            break;
          case 'sk-con-horizontal':
          case 'sk-con-vertical':
          case 'sk-con-distance':
          case 'sk-con-radius':
          case 'sk-con-parallel':
          case 'sk-con-perpendicular':
          case 'sk-con-equal_length':
          case 'sk-con-tangent':
          case 'sk-con-concentric':
          case 'sk-con-angle':
          case 'sk-con-midpoint':
            if (this.sketchEditor) {
              const kind = act.replace('sk-con-', '') as SketchConstraint2D['kind'];
              void this.sketchEditor.addConstraintByKind(kind).then((msg) => {
                this.logMessage(msg);
                this.updateViewportHud();
              });
            }
            break;
          case 'sk-conflict-demo':
            void this.sketchEditor?.injectConflictDemo().then(() => {
              this.logMessage('Sketch: conflicting constraint injected (red highlight)');
              this.updateViewportHud();
            });
            break;
          case 'sk-reset':
            this.sketchEditor?.loadSketch(createStarterSketch(), null);
            break;
          case 'sk-save-dag':
            void this.saveCurrentSketchToDag();
            break;
          case 'undo':
            void this.doUndo();
            break;
          case 'redo':
            void this.doRedo();
            break;
          case 'toggle-grid':
            this.showGrid = !this.showGrid;
            this.viewport?.setShowGrid(this.showGrid);
            this.refreshRibbon();
            break;
          case 'toggle-osnap':
            this.toggleOsnap();
            break;
          case 'toggle-ortho':
            this.toggleOrtho();
            break;
          case 'toggle-polar':
            this.togglePolar();
            break;
          case 'toggle-snap':
            this.snapEnabled = !this.snapEnabled;
            this.viewport?.setSnapEnabled(this.snapEnabled);
            this.refreshRibbon();
            this.refreshStatusBar();
            break;
          case 'fit-view':
            this.viewport?.fitView();
            break;
          case 'view-iso':
          case 'view-top':
          case 'view-front':
          case 'view-right':
            this.setView(act.replace('view-', '') as ViewPreset);
            break;
          case 'preview-start':
            void this.startPreview();
            break;
          case 'open-theme':
            this.openSettings();
            break;
          case 'toggle-icons':
            this.toggleIconColors();
            break;
          case 'new-doc':
            void this.newDoc();
            break;
          case 'save-doc':
            void this.saveFile();
            break;
          case 'open-doc':
            void this.openFileWithDialog();
            break;
          case 'export-dxf':
            void this.exportIo('dxf');
            break;
          case 'export-svg':
            void this.exportIo('svg');
            break;
          case 'export-pdf':
            void this.exportIo('pdf');
            break;
          case 'import-dxf':
            void this.importIoWithDialog('dxf');
            break;
          case 'import-svg':
            void this.importIoWithDialog('svg');
            break;
          case 'import-dwg':
            void this.importIoWithDialog('dwg');
            break;
          case 'dwg-status':
            void this.checkDwgBridge();
            break;
          case 'unit-mm':
          case 'unit-cm':
          case 'unit-m':
          case 'unit-in':
          case 'unit-ft':
            void this.setDisplayUnit(act.replace('unit-', '') as DisplayUnit);
            break;
        }
      });
    });
  }

  private rgbToHex(c: { r: number; g: number; b: number }): string {
    const h = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, '0');
    return `#${h(c.r)}${h(c.g)}${h(c.b)}`;
  }

  private hexToRgb(hex: string): { r: number; g: number; b: number; a: number } {
    const clean = hex.replace('#', '');
    if (!/^[0-9a-fA-F]{6}$/.test(clean)) return { r: 28, g: 28, b: 30, a: 255 };
    return {
      r: parseInt(clean.slice(0, 2), 16),
      g: parseInt(clean.slice(2, 4), 16),
      b: parseInt(clean.slice(4, 6), 16),
      a: 255,
    };
  }

  private refreshDocks(): void {
    const t = this.t();
    const isId = this.locale === 'id';
    const left = this.root.querySelector('#dock-left');
    const right = this.root.querySelector('#dock-right');
    if (!left || !right) return;

    const unit = this.state?.document.metadata.display_unit ?? 'mm';
    const entities = Object.values(this.state?.document.entities ?? {});
    const layers = Object.values(this.state?.document.layers ?? {});
    const blocks = Object.values(this.state?.document.blocks ?? {});
    const activeLayerId = this.state?.document.active_layer_id ?? '';

    const formatEntitySummary = (ent: (typeof entities)[number]): [string, string] => {
      const k = ent.kind;
      switch (k.type) {
        case 'line2_d': {
          const len = Math.hypot(k.end.x - k.start.x, k.end.y - k.start.y);
          return [t.tools.line, `L = ${formatMm(len, unit, 1)}`];
        }
        case 'circle2_d':
          return [t.tools.circle, `R = ${formatMm(k.radius_mm, unit, 1)}`];
        case 'polyline2_d':
          return [t.tools.polyline, `${k.points.length} pts${k.closed ? (isId ? ' • tertutup' : ' • closed') : ''}`];
        case 'arc2_d': {
          let sweep = k.end_angle_rad - k.start_angle_rad;
          while (sweep < 0) sweep += Math.PI * 2;
          const deg = ((sweep * 180) / Math.PI).toFixed(0);
          return [t.tools.arc, `R = ${formatMm(k.radius_mm, unit, 1)} • ${deg}°`];
        }
        case 'ellipse2_d':
          return [t.tools.ellipse, `${formatMm(k.rx_mm, unit, 0)} × ${formatMm(k.ry_mm, unit, 0)}`];
        case 'polygon2_d':
          return [t.tools.polygon, `${k.sides}${isId ? '-sisi' : '-sided'} • R=${formatMm(k.radius_mm, unit, 0)}`];
        case 'spline2_d':
          return [t.tools.spline, `${k.control_points.length} ctrl${k.closed ? (isId ? ' • tertutup' : ' • closed') : ''}`];
        case 'dimension_linear': {
          const len = Math.hypot(k.p2.x - k.p1.x, k.p2.y - k.p1.y);
          return [isId ? 'Dim Linear' : 'Linear Dim', formatMm(len, unit, 1)];
        }
        case 'dimension_radius':
          return [
            k.is_diameter ? (isId ? 'Dim Ø' : 'Dia Dim') : isId ? 'Dim R' : 'Radius Dim',
            `${k.is_diameter ? 'Ø' : 'R'}${formatMm(k.is_diameter ? k.radius_mm * 2 : k.radius_mm, unit, 1)}`,
          ];
        case 'dimension_angular':
          return [isId ? 'Dim Sudut' : 'Angle Dim', `R=${formatMm(k.radius_mm, unit, 0)}`];
        case 'text2_d':
          return [isId ? 'Teks' : 'Text', k.text.slice(0, 18)];
        case 'leader2_d':
          return ['Leader', k.text.slice(0, 18)];
        case 'hatch2_d':
          return ['Hatch', `${k.pattern} • ${k.spacing_mm} mm`];
        case 'block_ref': {
          const def = this.state?.document.blocks?.[k.block_id];
          return [isId ? 'Blok' : 'Block', `${def?.name ?? k.block_id.slice(0, 6)} ×${k.scale.toFixed(1)}`];
        }
      }
    };

    const dag = this.state?.document.feature_dag;
    const dagNodes = this.getOrderedDagNodes();
    const tabsHtml = `
      <div class="dock-tabs" role="tablist">
        <button type="button" class="dock-tab ${this.dockTab === 'objects' ? 'active' : ''}" data-dtab="objects">${isId ? 'Objek' : 'Obj'}<span class="tab-cnt">${entities.length}</span></button>
        <button type="button" class="dock-tab ${this.dockTab === 'layers' ? 'active' : ''}" data-dtab="layers">Layer<span class="tab-cnt">${layers.length}</span></button>
        <button type="button" class="dock-tab ${this.dockTab === 'blocks' ? 'active' : ''}" data-dtab="blocks">${isId ? 'Blok' : 'Blk'}<span class="tab-cnt">${blocks.length}</span></button>
        <button type="button" class="dock-tab ${this.dockTab === 'features' ? 'active' : ''}" data-dtab="features">${isId ? 'Fitur' : 'DAG'}<span class="tab-cnt">${dagNodes.length}</span></button>
      </div>
    `;

    let bodyHtml = '';
    if (this.dockTab === 'objects') {
      bodyHtml =
        entities.length === 0
          ? `<p style="margin:0;font-size:11px;color:var(--dc-text-muted)">${t.noEntities}</p>`
          : entities
              .map((ent) => {
                const sel = ent.id === this.selectedEntityId ? 'selected' : '';
                const [name, metric] = formatEntitySummary(ent);
                return `
                  <div class="entity-item ${sel}" data-ent="${ent.id}">
                    <div class="entity-meta">
                      <strong>${this.esc(name)}</strong>
                      <span>${this.esc(metric)}</span>
                    </div>
                    <button class="mini-del-btn" data-del="${ent.id}" type="button" title="${t.tools.delete}">
                      ${renderIcon('delete', 'danger', 14)}
                    </button>
                  </div>
                `;
              })
              .join('');
    } else if (this.dockTab === 'layers') {
      bodyHtml = `
        ${layers
          .map((lay) => {
            const isActive = lay.id === activeLayerId;
            const lt = lay.linetype ?? 'continuous';
            return `
              <div class="layer-card ${isActive ? 'active' : ''}">
                <div class="layer-top">
                  <input class="layer-color-input" type="color" data-lcolor="${lay.id}" value="${this.rgbToHex(lay.color)}" title="Color" />
                  <button type="button" class="layer-name-btn" data-lactive="${lay.id}" title="${isId ? 'Jadikan layer aktif' : 'Set active'}">
                    ${isActive ? '● ' : ''}${this.esc(lay.name)}
                  </button>
                  <button type="button" class="icon-mini-btn ${lay.visible ? 'on' : ''}" data-lvis="${lay.id}" title="${isId ? 'Tampil/Sembunyi' : 'Toggle visibility'}">
                    ${renderIcon(lay.visible ? 'eye' : 'eyeOff', 'mono', 13)}
                  </button>
                  <button type="button" class="icon-mini-btn ${lay.locked ? 'on' : ''}" data-llock="${lay.id}" title="${isId ? 'Kunci/Buka' : 'Toggle lock'}">
                    ${renderIcon(lay.locked ? 'lock' : 'unlock', 'mono', 13)}
                  </button>
                  ${
                    layers.length > 1 && !isActive
                      ? `<button type="button" class="icon-mini-btn" data-ldel="${lay.id}" title="${t.tools.delete}">${renderIcon('delete', 'danger', 12)}</button>`
                      : ''
                  }
                </div>
                <div class="layer-controls">
                  <select data-lltype="${lay.id}">
                    ${(['continuous', 'dashed', 'dash_dot', 'dotted', 'center', 'hidden'] as LineType[])
                      .map((opt) => `<option value="${opt}" ${lt === opt ? 'selected' : ''}>${opt}</option>`)
                      .join('')}
                  </select>
                  <select data-llw="${lay.id}" style="max-width:58px">
                    ${[0.13, 0.25, 0.35, 0.5, 0.7]
                      .map((w) => `<option value="${w}" ${Math.abs(lay.lineweight_mm - w) < 0.02 ? 'selected' : ''}>${w.toFixed(2)}</option>`)
                      .join('')}
                  </select>
                </div>
              </div>
            `;
          })
          .join('')}
        <form class="mini-form" id="add-layer-form">
          <input type="text" id="new-layer-name" placeholder="${isId ? 'Nama layer baru…' : 'New layer name…'}" required />
          <div class="mini-form-row">
            <input type="color" id="new-layer-color" value="#2563eb" class="layer-color-input" />
            <select id="new-layer-type">
              <option value="continuous">continuous</option>
              <option value="dashed">dashed</option>
              <option value="dash_dot">dash_dot</option>
              <option value="center">center</option>
              <option value="dotted">dotted</option>
              <option value="hidden">hidden</option>
            </select>
          </div>
          <button type="submit" class="mini-primary-btn">+ ${isId ? 'Tambah Layer' : 'Add Layer'}</button>
        </form>
      `;
    } else if (this.dockTab === 'blocks') {
      bodyHtml = `
        ${
          blocks.length === 0
            ? `<p style="margin:0;font-size:11px;color:var(--dc-text-muted)">${
                isId
                  ? 'Belum ada blok reusable. Buat dari objek gambar saat ini.'
                  : 'No reusable blocks yet. Create one from current entities.'
              }</p>`
            : blocks
                .map(
                  (blk) => `
                  <div class="layer-card">
                    <div class="layer-top">
                      <span style="display:grid;place-items:center">${renderIcon('block', 'create', 14)}</span>
                      <span class="layer-name-btn" style="cursor:default">${this.esc(blk.name)}</span>
                      <span style="font-size:10px;color:var(--dc-text-muted)">${blk.entities.length}</span>
                      <button type="button" class="icon-mini-btn" data-bdel="${blk.id}" title="${t.tools.delete}">${renderIcon('delete', 'danger', 12)}</button>
                    </div>
                    <div class="mini-form-row">
                      <button type="button" class="mini-secondary-btn" data-bins="${blk.id}" style="flex:1">${isId ? 'Sisipkan (0,0)' : 'Insert (0,0)'}</button>
                    </div>
                  </div>
                `,
                )
                .join('')
        }
        <form class="mini-form" id="add-block-form">
          <input type="text" id="new-block-name" placeholder="${isId ? 'Nama blok (mis. BautM8)' : 'Block name (e.g. BoltM8)'}" required />
          <button type="submit" class="mini-primary-btn">${isId ? '+ Simpan Jadi Blok' : '+ Save as Block'}</button>
        </form>
      `;
    } else if (this.dockTab === 'features') {
      const cache = this.state?.mesh_cache_stats;
      const solver = this.lastSolverDemo;
      const solverCard = solver
        ? (() => {
            const st = solver.result.status;
            let cls = '';
            let label = '';
            if (st.status === 'fully_constrained') {
              cls = 'fully';
              label = isId ? 'FULLY CONSTRAINED' : 'FULLY CONSTRAINED';
            } else if (st.status === 'conflicting') {
              cls = 'conflicting';
              label = `${isId ? 'KONFLIK' : 'CONFLICTING'} (err=${st.max_residual.toFixed(2)} mm)`;
            } else if (st.status === 'over_constrained') {
              label = `OVER CONSTRAINED (+${st.redundant})`;
            } else {
              label = `UNDER CONSTRAINED (DOF=${st.dof})`;
            }
            return `
              <div class="solver-status-card ${cls}">
                <strong>${isId ? 'Solver Sketsa' : 'Sketch Solver'}: ${this.esc(label)}</strong><br/>
                <span style="color:var(--dc-text-muted)">eq=${solver.result.equation_count} · var=${solver.result.variable_count} · rank=${solver.result.rank} · dof=${solver.result.dof}</span>
              </div>
            `;
          })()
        : '';

      bodyHtml = `
        <div class="dag-stat-bar">
          <span>${isId ? 'Recompute DAG' : 'DAG Recomputes'}: <strong>${dag?.total_recomputes ?? 0}</strong></span>
          <span>${cache ? `Cache ${cache.hits}/${cache.hits + cache.misses}` : ''}</span>
        </div>
        ${solverCard}
        ${
          dagNodes.length === 0
            ? `<p style="margin:6px 0 0;font-size:11px;color:var(--dc-text-muted)">${
                isId
                  ? 'Belum ada fitur solid 3D. Tambahkan Balok/Silinder/Bola/Kerucut dari tab Model 3D.'
                  : 'No 3D features yet. Add Box/Cylinder/Sphere/Cone from the Model 3D tab.'
              }</p>`
            : dagNodes
                .map((node) => {
                  let desc: string = node.kind.node_type;
                  let badgeCls = node.dirty ? 'dirty' : 'clean';
                  let badgeTxt = node.dirty ? 'dirty' : `ev:${node.eval_count}`;
                  let extraBtn = '';
                  if (node.kind.node_type === 'solid_primitive') {
                    const p = node.kind.primitive;
                    if (p.shape === 'box') desc = `Box ${p.width_mm}×${p.depth_mm}×${p.height_mm} mm`;
                    else if (p.shape === 'cylinder') desc = `Cyl R${p.radius_mm} H${p.height_mm} mm`;
                    else if (p.shape === 'sphere') desc = `Sphere R${p.radius_mm} mm`;
                    else desc = `Cone R${p.base_radius_mm}/${p.top_radius_mm ?? 0} H${p.height_mm}`;
                    extraBtn = `<div class="mini-form-row"><button type="button" class="mini-secondary-btn" data-fbump="${node.id}" style="flex:1">${isId ? '+10 mm Tinggi/Radius' : '+10 mm Size'}</button></div>`;
                  } else if (node.kind.node_type === 'sketch_feature') {
                    const sk = node.kind.sketch;
                    const lpCount = sk.closed_loops?.length ?? 0;
                    const pl = sk.plane.plane_type.toUpperCase();
                    desc = `Sketch ${pl} · ${sk.entities.length} geo · ${lpCount} ${isId ? 'profil' : 'loop'}`;
                    const st = sk.last_status;
                    if (st?.status === 'fully_constrained') {
                      badgeCls = 'fully';
                      badgeTxt = 'FULLY';
                    } else if (st?.status === 'conflicting') {
                      badgeCls = 'conflict';
                      badgeTxt = 'ERR';
                    } else if (st?.status === 'over_constrained') {
                      badgeCls = 'over';
                      badgeTxt = `OVR+${st.redundant}`;
                    } else if (st?.status === 'under_constrained') {
                      badgeCls = 'under';
                      badgeTxt = `DOF:${st.dof}`;
                    }
                    extraBtn = `<div class="mini-form-row"><button type="button" class="mini-secondary-btn" data-fedit-sk="${node.id}" style="flex:1">${isId ? 'Edit Sketsa' : 'Edit Sketch'}</button></div>`;
                  } else if (node.kind.node_type === 'extrude_feature') {
                    const opLbl = node.kind.op === 'cut' ? 'Cut' : 'Pad';
                    desc = `Extrude ${opLbl} · ${node.kind.depth_mm.toFixed(1)} mm (loop #${node.kind.loop_index})`;
                    extraBtn = `<div class="mini-form-row"><button type="button" class="mini-secondary-btn" data-fbump-ext="${node.id}" style="flex:1">${isId ? '+5 mm Kedalaman' : '+5 mm Depth'}</button></div>`;
                  } else if (node.kind.node_type === 'revolve_feature') {
                    const deg = ((node.kind.angle_rad * 180) / Math.PI).toFixed(0);
                    desc = `Revolve · ${deg}° (${node.kind.axis.axis_type})`;
                  } else if (node.kind.node_type === 'boolean_feature') {
                    desc = `Boolean ${node.kind.kind.toUpperCase()}`;
                  } else if (node.kind.node_type === 'edge_modify_feature') {
                    const sp = node.kind.spec;
                    desc =
                      sp.modify_type === 'fillet'
                        ? `Fillet R${sp.radius_mm.toFixed(1)} mm`
                        : `Chamfer ${sp.distance_mm.toFixed(1)} mm`;
                  }
                  return `
                    <div class="layer-card">
                      <div class="layer-top">
                        <span class="layer-name-btn" style="cursor:default">${this.esc(node.name)}</span>
                        <span class="dag-badge ${badgeCls}">${badgeTxt}</span>
                        <button type="button" class="icon-mini-btn" data-fdel="${node.id}" title="${t.tools.delete}">${renderIcon('delete', 'danger', 12)}</button>
                      </div>
                      <div style="font-size:10px;color:var(--dc-text-muted)">${this.esc(desc)}</div>
                      ${extraBtn}
                    </div>
                  `;
                })
                .join('')
        }
      `;
    }

    left.innerHTML = `${tabsHtml}<div class="dock-scroll">${bodyHtml}</div>`;

    left.querySelectorAll<HTMLButtonElement>('[data-dtab]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.dockTab = btn.dataset.dtab as DockTab;
        this.refreshDocks();
      });
    });

    // Objects bindings
    left.querySelectorAll<HTMLElement>('[data-ent]').forEach((row) => {
      row.addEventListener('click', (e) => {
        if ((e.target as HTMLElement).closest('[data-del]')) return;
        this.selectedEntityId = row.dataset.ent ?? null;
        this.viewport?.setSelectedEntity(this.selectedEntityId);
        this.refreshDocks();
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-del]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.del;
        if (id) void this.deleteEntity(id);
      });
    });

    // Layer bindings
    left.querySelectorAll<HTMLButtonElement>('[data-lactive]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.lactive;
        if (id) void this.setActiveLayer(id);
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-lvis]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.lvis;
        const lay = id ? this.state?.document.layers[id] : undefined;
        if (id && lay) void this.updateLayer(id, { visible: !lay.visible });
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-llock]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.llock;
        const lay = id ? this.state?.document.layers[id] : undefined;
        if (id && lay) void this.updateLayer(id, { locked: !lay.locked });
      });
    });
    left.querySelectorAll<HTMLInputElement>('[data-lcolor]').forEach((inp) => {
      inp.addEventListener('change', () => {
        const id = inp.dataset.lcolor;
        if (id) void this.updateLayer(id, { color: this.hexToRgb(inp.value) });
      });
    });
    left.querySelectorAll<HTMLSelectElement>('[data-lltype]').forEach((sel) => {
      sel.addEventListener('change', () => {
        const id = sel.dataset.lltype;
        if (id) void this.updateLayer(id, { linetype: sel.value as LineType });
      });
    });
    left.querySelectorAll<HTMLSelectElement>('[data-llw]').forEach((sel) => {
      sel.addEventListener('change', () => {
        const id = sel.dataset.llw;
        if (id) void this.updateLayer(id, { lineweight_mm: Number(sel.value) });
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-ldel]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.ldel;
        if (id) void this.deleteLayer(id);
      });
    });
    left.querySelector<HTMLFormElement>('#add-layer-form')?.addEventListener('submit', (e) => {
      e.preventDefault();
      const name = left.querySelector<HTMLInputElement>('#new-layer-name')?.value.trim();
      const hex = left.querySelector<HTMLInputElement>('#new-layer-color')?.value ?? '#2563eb';
      const lt = (left.querySelector<HTMLSelectElement>('#new-layer-type')?.value ?? 'continuous') as LineType;
      if (name) void this.createLayer(name, hex, 0.25, lt);
    });

    // Block bindings
    left.querySelectorAll<HTMLButtonElement>('[data-bins]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.bins;
        if (id) void this.insertBlock(id, { x: 40, y: 20 }, 1.0, 0.0);
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-bdel]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.bdel;
        if (id) void this.deleteBlock(id);
      });
    });
    left.querySelector<HTMLFormElement>('#add-block-form')?.addEventListener('submit', (e) => {
      e.preventDefault();
      const name = left.querySelector<HTMLInputElement>('#new-block-name')?.value.trim();
      if (name) void this.createBlockFromSelection(name);
    });
    left.querySelectorAll<HTMLButtonElement>('[data-fdel]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.fdel;
        if (id) void this.deleteFeature(id);
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-fbump]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.fbump;
        if (id) void this.bumpSolidDimension(id);
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-fbump-ext]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.fbumpExt;
        if (id) void this.bumpExtrudeDepth(id);
      });
    });
    left.querySelectorAll<HTMLButtonElement>('[data-fedit-sk]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.dataset.feditSk;
        const node = id ? this.state?.document.feature_dag?.nodes[id] : undefined;
        if (node && node.kind.node_type === 'sketch_feature' && this.sketchEditor) {
          this.sketchEditor.loadSketch(node.kind.sketch, node.id);
          void this.setViewportMode('sketch');
        }
      });
    });

    const meta = this.state?.document.metadata;
    const origin = this.state?.document.origin.offset_mm ?? { x: 0, y: 0, z: 0 };
    const logs = this.state?.recent_commands ?? [];

    right.innerHTML = `
      <div class="dock-header">${t.dockRightTitle}</div>
      <div class="dock-scroll">
        <div class="prop-group">
          <div style="font-weight:700;font-size:11px">${t.docInfo}</div>
          <div style="font-size:10.5px;color:var(--dc-text-muted)">${t.internalUnitNote}</div>
          <div class="prop-row"><span>${t.schemaVersion}</span><span class="mono-val">v${meta?.schema_version ?? 1}</span></div>
          <div class="prop-row">
            <span>${t.displayUnit}</span>
            <select id="prop-unit">
              ${(['mm', 'cm', 'm', 'in', 'ft'] as DisplayUnit[])
                .map((u) => `<option value="${u}" ${unit === u ? 'selected' : ''}>${u}</option>`)
                .join('')}
            </select>
          </div>
          <div class="prop-row">
            <span>${t.paperSize}</span>
            <select id="prop-paper">
              ${(['A4', 'A3', 'A2', 'A1', 'A0'] as PaperSize[])
                .map((p) => `<option value="${p}" ${meta?.paper_size === p ? 'selected' : ''}>${p}</option>`)
                .join('')}
            </select>
          </div>
          <div class="prop-row">
            <span>${t.projection}</span>
            <select id="prop-proj">
              <option value="first_angle_iso_sni" ${meta?.projection_angle === 'first_angle_iso_sni' ? 'selected' : ''}>${t.isoSni}</option>
              <option value="third_angle_ansi" ${meta?.projection_angle === 'third_angle_ansi' ? 'selected' : ''}>${t.ansi}</option>
            </select>
          </div>
          <div class="prop-row">
            <span>${t.originOffset}</span>
            <span class="mono-val">${origin.x.toFixed(0)}, ${origin.y.toFixed(0)}</span>
          </div>
        </div>
        <div class="prop-group" style="border-bottom:none">
          <div style="font-weight:700;font-size:11px">${t.auditLog}</div>
          ${
            logs.length === 0
              ? `<p style="margin:0;font-size:10.5px;color:var(--dc-text-muted)">${t.noAuditYet}</p>`
              : `<ul class="audit-list">${logs
                  .slice(0, 8)
                  .map(
                    (l) =>
                      `<li class="audit-item"><span class="src">${this.esc(l.source)}</span><span>${this.esc(
                        l.label ?? l.command,
                      )}</span></li>`,
                  )
                  .join('')}</ul>`
          }
        </div>
      </div>
    `;

    right.querySelector('#prop-unit')?.addEventListener('change', (e) => {
      void this.setDisplayUnit((e.target as HTMLSelectElement).value as DisplayUnit);
    });
    right.querySelector('#prop-paper')?.addEventListener('change', (e) => {
      const sz = (e.target as HTMLSelectElement).value as PaperSize;
      void this.setPaper(sz);
    });
    right.querySelector('#prop-proj')?.addEventListener('change', (e) => {
      void this.setProjection((e.target as HTMLSelectElement).value as ProjectionAngle);
    });
  }

  private getToolHint(): string {
    const t = this.t();
    const id = this.locale === 'id';
    const picked = Boolean(this.pendingEntityId);
    switch (this.activeTool) {
      case 'line':
        return t.msgLineHint;
      case 'polyline':
        return id
          ? 'Polyline: klik titik berurutan, lalu Enter atau klik ganda untuk selesai.'
          : 'Polyline: click consecutive points, then Enter or double-click to finish.';
      case 'circle':
        return t.msgCircleHint;
      case 'arc':
        return id
          ? 'Busur (Arc): klik pusat → jari-jari/awal → sudut akhir.'
          : 'Arc: click center → radius/start → end angle.';
      case 'ellipse':
        return id
          ? 'Elips: klik pusat → sudut/radius (rx, ry).'
          : 'Ellipse: click center → corner/radius (rx, ry).';
      case 'polygon':
        return id
          ? 'Poligon (6 sisi): klik pusat → jari-jari.'
          : 'Polygon (6 sides): click center → radius.';
      case 'spline':
        return id
          ? 'Spline: klik titik kontrol, lalu Enter atau klik ganda untuk selesai.'
          : 'Spline: click control points, then Enter or double-click to finish.';
      case 'move':
        return picked
          ? (id ? 'Geser: klik titik tujuan.' : 'Move: click destination point.')
          : (id ? 'Geser: klik objek yang ingin dipindahkan.' : 'Move: click an entity to move.');
      case 'copy':
        return picked
          ? (id ? 'Salin: klik titik penempatan salinan.' : 'Copy: click destination point.')
          : (id ? 'Salin: klik objek yang ingin disalin.' : 'Copy: click an entity to copy.');
      case 'rotate':
        return picked
          ? (id ? 'Putar (+90°): klik titik poros putar.' : 'Rotate (+90°): click pivot point.')
          : (id ? 'Putar: klik objek terlebih dahulu.' : 'Rotate: click an entity first.');
      case 'scale':
        return picked
          ? (id ? 'Skala (1.25×): klik titik pusat skala.' : 'Scale (1.25×): click base point.')
          : (id ? 'Skala: klik objek terlebih dahulu.' : 'Scale: click an entity first.');
      case 'mirror':
        return picked
          ? (id ? 'Cermin: klik titik sumbu cermin vertikal.' : 'Mirror: click point on vertical mirror axis.')
          : (id ? 'Cermin: klik objek yang ingin dicerminkan.' : 'Mirror: click an entity to mirror.');
      case 'offset':
        return picked
          ? (id ? 'Offset (10 mm): klik sisi arah offset.' : 'Offset (10 mm): click side to offset toward.')
          : (id ? 'Offset: klik garis atau lingkaran terlebih dahulu.' : 'Offset: click a line or circle first.');
      case 'trim':
        return picked
          ? (id ? 'Trim: klik garis pemotong.' : 'Trim: click cutting line.')
          : (id ? 'Trim: klik garis target di bagian yang akan dipotong.' : 'Trim: click target line near side to trim.');
      case 'extend':
        return picked
          ? (id ? 'Extend: klik garis batas tujuan.' : 'Extend: click boundary line.')
          : (id ? 'Extend: klik garis target di ujung yang diperpanjang.' : 'Extend: click target line near end to extend.');
      case 'fillet':
        return picked
          ? (id ? 'Fillet (R=10 mm): klik garis kedua.' : 'Fillet (R=10 mm): click second line.')
          : (id ? 'Fillet (R=10 mm): klik garis pertama.' : 'Fillet (R=10 mm): click first line.');
      case 'chamfer':
        return picked
          ? (id ? 'Chamfer (10×10 mm): klik garis kedua.' : 'Chamfer (10×10 mm): click second line.')
          : (id ? 'Chamfer (10×10 mm): klik garis pertama.' : 'Chamfer (10×10 mm): click first line.');
      case 'delete':
        return t.msgDeleteHint;
      default:
        return '';
    }
  }

  private refreshPreviewAndHint(): void {
    const t = this.t();
    const banner = this.root.querySelector<HTMLElement>('#preview-banner');
    if (banner) {
      const active = Boolean(this.state?.preview_active);
      banner.hidden = !active;
      if (active) {
        banner.innerHTML = `
          <span>${t.previewBanner}</span>
          <button class="accept" id="btn-accept-pv" type="button">${t.tools.acceptPreview}</button>
          <button id="btn-cancel-pv" type="button">${t.tools.cancelPreview}</button>
        `;
        banner.querySelector('#btn-accept-pv')?.addEventListener('click', () => void this.acceptPreview());
        banner.querySelector('#btn-cancel-pv')?.addEventListener('click', () => void this.cancelPreview());
      }
    }

    const hint = this.root.querySelector<HTMLElement>('#empty-hint');
    if (hint) {
      const toolHint = this.getToolHint();
      hint.hidden = !toolHint;
      hint.textContent = toolHint;
    }
  }

  private refreshCommandBar(): void {
    const t = this.t();
    const lbl = this.root.querySelector('#cmd-prompt-label');
    const inp = this.root.querySelector<HTMLInputElement>('#cmd-input');
    const run = this.root.querySelector('#cmd-run-btn');
    const hist = this.root.querySelector('#cmd-history');
    if (lbl) lbl.textContent = t.commandPrompt;
    if (inp) inp.placeholder = t.commandHint;
    if (run) run.textContent = t.run;
    if (hist && this.commandHistory[0]) hist.textContent = this.commandHistory[0];
  }

  private refreshStatusBar(): void {
    const bar = this.root.querySelector('#status-bar');
    if (!bar) return;
    const unit = this.state?.document.metadata.display_unit ?? 'mm';
    const count = this.state?.entity_count ?? 0;
    const modeLabel = this.uiMode === 'full' ? this.t().modeFull : this.t().modeSimple;
    const view = (this.viewport?.getViewPreset() ?? 'iso').toUpperCase();
    const flags = [
      this.osnapEnabled ? (this.snapLabel ? `OSNAP:${this.snapLabel}` : 'OSNAP') : '',
      this.orthoEnabled ? 'ORTHO' : '',
      this.polarEnabled ? 'POLAR' : '',
    ]
      .filter(Boolean)
      .join(' • ');
    bar.innerHTML = `
      <span>X: ${formatMm(this.cursorWorld.x, unit, 1)}  |  Y: ${formatMm(this.cursorWorld.y, unit, 1)}  |  Z: ${formatMm(this.cursorWorld.z, unit, 1)}${flags ? `  |  ${flags}` : ''}</span>
      <span>${modeLabel}  •  ${view}  •  ${count} ${this.t().entitiesLabel.toLowerCase()}  •  f64 / mm</span>
    `;
  }

  private openSettings(): void {
    const dlg = this.root.querySelector<HTMLDialogElement>('#settings-dialog');
    const title = this.root.querySelector('#settings-title');
    const reset = this.root.querySelector('#settings-reset');
    const close = this.root.querySelector('#settings-close');
    if (title) title.textContent = this.t().dialogThemeTitle;
    if (reset) reset.textContent = this.t().resetDefaults;
    if (close) close.textContent = this.t().close;
    this.renderSettingsBody();
    dlg?.showModal();
  }

  private renderSettingsBody(): void {
    const t = this.t();
    const body = this.root.querySelector('#settings-body');
    if (!body) return;

    const fields: Array<{ key: keyof ThemeTokens; label: string }> = [
      { key: 'ribbon', label: t.colorRibbon },
      { key: 'canvas', label: t.colorCanvas },
      { key: 'gridMinor', label: t.colorGridMinor },
      { key: 'gridMajor', label: t.colorGridMajor },
      { key: 'axisX', label: t.colorAxisX },
      { key: 'axisY', label: t.colorAxisY },
      { key: 'axisZ', label: t.colorAxisZ },
      { key: 'panel', label: t.colorPanel },
      { key: 'text', label: t.colorText },
      { key: 'highlight', label: t.colorHighlight },
    ];

    body.innerHTML = `
      <div>
        <div style="font-weight:700;margin-bottom:6px">${t.themePreset}</div>
        <div class="btn-row">
          <button class="btn ${this.themeName === 'light' ? 'primary' : ''}" id="preset-light" type="button">${t.themeLight}</button>
          <button class="btn ${this.themeName === 'dark' ? 'primary' : ''}" id="preset-dark" type="button">${t.themeDark}</button>
          <button class="btn ${this.themeName === 'custom' ? 'primary' : ''}" id="preset-custom" type="button">${t.themeCustom}</button>
          <button class="btn" id="theme-export" type="button">${t.exportTheme}</button>
          <button class="btn" id="theme-import" type="button">${t.importTheme}</button>
          <input type="file" id="theme-import-file" accept=".json,application/json" hidden />
        </div>
      </div>

      <div class="color-grid">
        ${fields
          .map(
            (f) => `
          <label class="color-field">
            <span>${f.label}</span>
            <input type="color" data-color="${f.key}" value="${this.themeTokens[f.key]}" />
          </label>
        `,
          )
          .join('')}
      </div>

      <label style="display:flex;align-items:center;gap:8px;cursor:pointer">
        <input type="checkbox" id="opt-icon-colors" ${this.iconColors ? 'checked' : ''} />
        <span>${t.enableIconColors}</span>
      </label>

      <div class="prop-row">
        <span style="font-weight:700;color:var(--dc-text)">${t.languageLabel}</span>
        <select id="opt-lang">
          <option value="id" ${this.locale === 'id' ? 'selected' : ''}>Bahasa Indonesia</option>
          <option value="en" ${this.locale === 'en' ? 'selected' : ''}>English</option>
        </select>
      </div>

      <div>
        <div style="font-weight:700;margin-bottom:6px">${t.shortcutsTitle}</div>
        <div class="shortcut-grid">
          <label class="shortcut-item"><span>${t.tools.line}</span><input data-sc="line" maxlength="1" value="${this.shortcuts.line}" /></label>
          <label class="shortcut-item"><span>${t.tools.circle}</span><input data-sc="circle" maxlength="1" value="${this.shortcuts.circle}" /></label>
          <label class="shortcut-item"><span>${t.tools.select}</span><input data-sc="select" maxlength="1" value="${this.shortcuts.select}" /></label>
          <label class="shortcut-item"><span>${t.tools.delete}</span><input data-sc="delete" maxlength="1" value="${this.shortcuts.delete}" /></label>
        </div>
      </div>
    `;

    body.querySelector('#preset-light')?.addEventListener('click', () => {
      this.applyPresetTheme('light');
      this.renderSettingsBody();
    });
    body.querySelector('#preset-dark')?.addEventListener('click', () => {
      this.applyPresetTheme('dark');
      this.renderSettingsBody();
    });
    body.querySelector('#preset-custom')?.addEventListener('click', () => {
      this.themeName = 'custom';
      this.saveThemePreference();
      this.renderSettingsBody();
    });
    body.querySelector('#theme-export')?.addEventListener('click', () => {
      const blob = new Blob([JSON.stringify(this.themeTokens, null, 2)], {
        type: 'application/json',
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = 'draften-theme.json';
      a.click();
      URL.revokeObjectURL(url);
    });
    const importInput = body.querySelector<HTMLInputElement>('#theme-import-file');
    body.querySelector('#theme-import')?.addEventListener('click', () => importInput?.click());
    importInput?.addEventListener('change', async () => {
      const file = importInput.files?.[0];
      if (!file || file.size > 64 * 1024) return;
      try {
        const parsed = JSON.parse(await file.text()) as Partial<ThemeTokens>;
        const isHex = (v: unknown): v is string =>
          typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v);
        if (
          isHex(parsed.ribbon) &&
          isHex(parsed.canvas) &&
          isHex(parsed.gridMajor) &&
          isHex(parsed.gridMinor) &&
          isHex(parsed.panel) &&
          isHex(parsed.text) &&
          isHex(parsed.highlight)
        ) {
          this.themeName = 'custom';
          this.themeTokens = normalizeThemeTokens({
            ribbon: parsed.ribbon,
            canvas: parsed.canvas,
            gridMajor: parsed.gridMajor,
            gridMinor: parsed.gridMinor,
            axisX: isHex(parsed.axisX) ? parsed.axisX : undefined,
            axisY: isHex(parsed.axisY) ? parsed.axisY : undefined,
            axisZ: isHex(parsed.axisZ) ? parsed.axisZ : undefined,
            panel: parsed.panel,
            text: parsed.text,
            highlight: parsed.highlight,
          });
          applyThemeToDocument(this.themeName, this.themeTokens);
          this.viewport?.setTheme(this.themeTokens);
        this.viewport3d?.setTheme(this.themeTokens);
    this.sketchEditor?.setTheme(this.themeTokens);
          this.saveThemePreference();
          this.renderSettingsBody();
          this.logMessage(`Theme imported: ${file.name}`);
        } else {
          this.logMessage('Error: invalid theme JSON format (expected 6-digit hex tokens).');
        }
      } catch (err) {
        this.logMessage(`Error: ${String(err)}`);
      }
    });
    body.querySelectorAll<HTMLInputElement>('[data-color]').forEach((inp) => {
      inp.addEventListener('input', () => {
        const key = inp.dataset.color as keyof ThemeTokens;
        this.themeName = 'custom';
        this.themeTokens = { ...this.themeTokens, [key]: inp.value };
        applyThemeToDocument(this.themeName, this.themeTokens);
        this.viewport?.setTheme(this.themeTokens);
        this.saveThemePreference();
      });
    });
    body.querySelector('#opt-icon-colors')?.addEventListener('change', (e) => {
      this.iconColors = (e.target as HTMLInputElement).checked;
      document.documentElement.dataset.icons = this.iconColors ? 'color' : 'mono';
      localStorage.setItem(STORAGE_ICONS_KEY, this.iconColors ? 'color' : 'mono');
    });
    body.querySelector('#opt-lang')?.addEventListener('change', (e) => {
      this.setLocale((e.target as HTMLSelectElement).value as Locale);
      this.openSettings();
    });
    body.querySelectorAll<HTMLInputElement>('[data-sc]').forEach((inp) => {
      inp.addEventListener('change', () => {
        const key = inp.dataset.sc as keyof ShortcutsConfig;
        const val = inp.value.trim().toLowerCase();
        if (val) {
          this.shortcuts[key] = val;
          localStorage.setItem(STORAGE_SHORTCUTS_KEY, JSON.stringify(this.shortcuts));
        }
      });
    });
  }

  private openTutorial(): void {
    this.tutorialStep = 0;
    const dlg = this.root.querySelector<HTMLDialogElement>('#tutorial-dialog');
    const title = this.root.querySelector('#tutorial-title');
    if (title) title.textContent = this.t().tutorialTitle;
    this.renderTutorialBody();
    dlg?.showModal();
  }

  private renderTutorialBody(): void {
    const t = this.t();
    const step = t.tutorialSteps[this.tutorialStep];
    const body = this.root.querySelector('#tut-body');
    const prev = this.root.querySelector<HTMLButtonElement>('#tut-prev');
    const next = this.root.querySelector<HTMLButtonElement>('#tut-next');
    if (body && step) {
      body.innerHTML = `
        <h2 style="margin:0;font-size:13.5px">${this.esc(step.title)}</h2>
        <p style="margin:0;line-height:1.5;color:var(--dc-text-muted)">${this.esc(step.body)}</p>
        <div style="font-size:11px;color:var(--dc-text-muted)">${this.tutorialStep + 1} / ${t.tutorialSteps.length}</div>
      `;
    }
    if (prev) {
      prev.textContent = t.prev;
      prev.disabled = this.tutorialStep === 0;
    }
    if (next) {
      next.textContent = this.tutorialStep === t.tutorialSteps.length - 1 ? t.done : t.next;
    }
  }

  private setMode(mode: UiMode): void {
    this.uiMode = mode;
    document.documentElement.dataset.mode = mode;
    this.refreshDynamicUi();
    requestAnimationFrame(() => this.viewport?.resize());
  }

  private setLocale(locale: Locale): void {
    this.locale = locale;
    document.documentElement.lang = locale;
    localStorage.setItem(STORAGE_LOCALE_KEY, locale);
    this.refreshDynamicUi();
  }

  private setTool(tool: ToolId): void {
    this.activeTool = tool;
    this.pendingEntityId = null;
    this.modifyAnchor = null;
    this.viewport?.setSecondaryEntity(null);
    this.viewport?.setTool(tool);
    this.refreshRibbon();
    this.refreshPreviewAndHint();
    this.logMessage(this.getToolHint() || this.t().msgSelectHint);
  }

  private toggleOsnap(): void {
    this.osnapEnabled = !this.osnapEnabled;
    if (!this.osnapEnabled) this.snapLabel = '';
    this.viewport?.setOsnapEnabled(this.osnapEnabled);
    this.refreshRibbon();
    this.refreshStatusBar();
    this.logMessage(`OSNAP → ${this.osnapEnabled ? 'ON' : 'OFF'}`);
  }

  private toggleOrtho(): void {
    this.orthoEnabled = !this.orthoEnabled;
    if (this.orthoEnabled && this.polarEnabled) {
      this.polarEnabled = false;
      this.viewport?.setPolarEnabled(false);
    }
    this.viewport?.setOrthoEnabled(this.orthoEnabled);
    this.refreshRibbon();
    this.refreshStatusBar();
    this.logMessage(`ORTHO → ${this.orthoEnabled ? 'ON' : 'OFF'}`);
  }

  private togglePolar(): void {
    this.polarEnabled = !this.polarEnabled;
    if (this.polarEnabled && this.orthoEnabled) {
      this.orthoEnabled = false;
      this.viewport?.setOrthoEnabled(false);
    }
    this.viewport?.setPolarEnabled(this.polarEnabled);
    this.refreshRibbon();
    this.refreshStatusBar();
    this.logMessage(`POLAR → ${this.polarEnabled ? 'ON' : 'OFF'}`);
  }

  private setView(preset: ViewPreset): void {
    this.viewport?.setViewPreset(preset);
    this.viewport3d?.setPreset(preset);
    this.refreshRibbon();
    this.refreshStatusBar();
  }

  private applyPresetTheme(name: 'light' | 'dark'): void {
    this.themeName = name;
    this.themeTokens = { ...(name === 'dark' ? DARK_THEME : LIGHT_THEME) };
    applyThemeToDocument(name, this.themeTokens);
    this.viewport?.setTheme(this.themeTokens);
    this.viewport3d?.setTheme(this.themeTokens);
    this.sketchEditor?.setTheme(this.themeTokens);
    this.saveThemePreference();
  }

  private bindViewport3dEvents(canvas: HTMLCanvasElement): void {
    let dragging = false;
    let moved = false;
    let lastX = 0;
    let lastY = 0;

    canvas.addEventListener('pointerdown', (e) => {
      dragging = true;
      moved = false;
      lastX = e.clientX;
      lastY = e.clientY;
      canvas.setPointerCapture(e.pointerId);
    });

    canvas.addEventListener('pointermove', (e) => {
      if (!dragging || !this.viewport3d) return;
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      if (Math.hypot(dx, dy) > 2) moved = true;
      lastX = e.clientX;
      lastY = e.clientY;
      if (e.shiftKey || e.buttons === 2) {
        this.viewport3d.panScreen(dx, dy);
      } else {
        this.viewport3d.orbit(-dx * 0.0085, dy * 0.0075);
      }
    });

    canvas.addEventListener('pointerup', (e) => {
      dragging = false;
      if (!moved && this.viewport3d) {
        const rect = canvas.getBoundingClientRect();
        const ray = this.viewport3d.computePickRay(e.clientX - rect.left, e.clientY - rect.top);
        void draftenApi
          .pick3d(ray.origin, ray.direction)
          .then((res) => {
            this.lastPickHit = res.hit;
            this.viewport3d?.setPickedFaceId(res.hit ? res.hit.face_id : null);
            if (res.hit) {
              this.lastPickMessage = `BVH Hit · Face #${res.hit.face_id} · ${res.hit.distance_mm.toFixed(1)} mm`;
              this.logMessage(this.lastPickMessage);
            } else {
              this.lastPickMessage = '';
            }
            this.updateViewportHud();
          })
          .catch(() => {
            /* ignore pick errors on empty scene */
          });
      }
    });

    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        this.viewport3d?.zoom(e.deltaY > 0 ? 1.12 : 0.89);
      },
      { passive: false },
    );

    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  }

  private async setViewportMode(mode: '2d' | '3d' | 'sketch'): Promise<void> {
    this.viewportMode = mode;
    const c2d = this.root.querySelector<HTMLCanvasElement>('#cad-canvas');
    const c3d = this.root.querySelector<HTMLCanvasElement>('#cad-canvas-3d');
    const csk = this.root.querySelector<HTMLCanvasElement>('#cad-canvas-sketch');
    if (c2d) c2d.hidden = mode !== '2d';
    if (c3d) c3d.hidden = mode !== '3d';
    if (csk) csk.hidden = mode !== 'sketch';
    const frame = this.root.querySelector<HTMLElement>('#viewport-frame');
    if (mode === '3d') {
      if (frame) {
        const rect = frame.getBoundingClientRect();
        this.viewport3d?.resize(rect.width, rect.height);
      }
      await this.syncMesh3dBinary();
    } else if (mode === 'sketch') {
      if (frame) {
        const rect = frame.getBoundingClientRect();
        this.sketchEditor?.resize(rect.width, rect.height);
      }
      await this.sketchEditor?.solveNow();
    }
    this.updateViewportHud();
    this.refreshRibbon();
  }

  private async syncMesh3dBinary(): Promise<void> {
    if (!this.viewport3d) return;
    try {
      const buf = await draftenApi.getSceneMeshBinary();
      this.viewport3d.updateBinaryMesh(buf);
      this.updateViewportHud();
    } catch (err) {
      this.logMessage(`3D DRFM error: ${String(err)}`);
    }
  }

  private updateViewportHud(): void {
    this.root.querySelectorAll<HTMLButtonElement>('[data-vpmode]').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.vpmode === this.viewportMode);
    });
    const badge = this.root.querySelector<HTMLElement>('#vp-backend-badge');
    if (badge) {
      badge.className = 'vp-backend-badge';
      if (this.viewportMode === '3d' && this.viewport3d) {
        const s = this.viewport3d.getMeshSummary();
        badge.textContent = `${this.viewport3d.backendName} · ${s.triangles} tri · ${s.bytes} B`;
      } else if (this.viewportMode === 'sketch' && this.sketchEditor) {
        const st = this.sketchEditor.lastReport?.result.status ?? this.sketchEditor.sketch.last_status;
        const loops = this.sketchEditor.lastReport?.closed_loops ?? this.sketchEditor.sketch.closed_loops ?? [];
        const totalArea = loops.reduce((s, l) => s + Math.abs(l.signed_area_mm2), 0);
        const pl = this.sketchEditor.sketch.plane.plane_type.toUpperCase();
        let statusText = 'UNDER';
        if (st?.status === 'fully_constrained') {
          badge.classList.add('st-fully');
          statusText = 'FULLY';
        } else if (st?.status === 'conflicting') {
          badge.classList.add('st-conflict');
          statusText = `KONFLIK err=${st.max_residual.toFixed(2)}mm`;
        } else if (st?.status === 'over_constrained') {
          badge.classList.add('st-over');
          statusText = `OVER +${st.redundant}`;
        } else if (st?.status === 'under_constrained') {
          badge.classList.add('st-under');
          statusText = `UNDER DOF=${st.dof}`;
        }
        badge.textContent = `${pl} · ${statusText} · ${loops.length} profil (${totalArea.toFixed(0)} mm²)`;
      } else {
        badge.textContent = 'Canvas 2D';
      }
    }
    const toast = this.root.querySelector<HTMLElement>('#vp-pick-toast');
    if (toast) {
      if (this.viewportMode === '3d' && this.lastPickMessage && this.lastPickHit) {
        toast.hidden = false;
        toast.textContent = `${this.lastPickMessage} (tri ${this.lastPickHit.triangle_index})`;
      } else if (this.viewportMode === '3d' && this.lastPickMessage) {
        toast.hidden = false;
        toast.textContent = this.lastPickMessage;
      } else {
        toast.hidden = true;
      }
    }
  }

  private getOrderedDagNodes(): FeatureNode[] {
    const dag = this.state?.document.feature_dag;
    if (!dag) return [];
    const ids = dag.order.length > 0 ? dag.order : Object.keys(dag.nodes);
    return ids.map((id) => dag.nodes[id]).filter((n): n is FeatureNode => Boolean(n));
  }

  private getActiveSolidNodes(): FeatureNode[] {
    const nodes = this.getOrderedDagNodes();
    const consumed = new Set<string>();
    for (const n of nodes) {
      const k = n.kind;
      if (k.node_type === 'extrude_feature' && k.target_solid) {
        consumed.add(k.target_solid);
      } else if (k.node_type === 'boolean_feature') {
        consumed.add(k.base_solid);
        consumed.add(k.tool_solid);
      } else if (k.node_type === 'edge_modify_feature') {
        consumed.add(k.target_solid);
      }
    }
    return nodes.filter((n) => {
      if (!n.visible || consumed.has(n.id)) return false;
      const t = n.kind.node_type;
      return (
        t === 'solid_primitive' ||
        t === 'extrude_feature' ||
        t === 'revolve_feature' ||
        t === 'boolean_feature' ||
        t === 'edge_modify_feature'
      );
    });
  }

  private findLatestSketchNode(): FeatureNode | null {
    const nodes = this.getOrderedDagNodes();
    for (let i = nodes.length - 1; i >= 0; i--) {
      const n = nodes[i];
      if (n.kind.node_type === 'sketch_feature' && (n.kind.sketch.closed_loops?.length ?? 0) > 0) {
        return n;
      }
    }
    return null;
  }

  private buildPlaneFromPickHit(hit: PickHit): SketchPlane | null {
    if (!hit.topo_ref) return null;
    const orig = hit.face_origin_mm ?? hit.hit_point_rte;
    return {
      plane_type: 'planar_face',
      target: hit.topo_ref,
      origin_mm: { x: orig[0], y: orig[1], z: orig[2] },
      normal: hit.normal ?? [0, 0, 1],
    };
  }

  private resolveFallbackTopCapPlane(): SketchPlane | null {
    const active = this.getActiveSolidNodes();
    if (active.length === 0) return null;
    const targetNode = active[active.length - 1];
    let ox = 0;
    let oy = 0;
    let topZ = 18;
    if (targetNode.kind.node_type === 'solid_primitive') {
      ox = targetNode.kind.origin_mm.x;
      oy = targetNode.kind.origin_mm.y;
      const p = targetNode.kind.primitive;
      const h =
        p.shape === 'box' || p.shape === 'cylinder' || p.shape === 'cone'
          ? p.height_mm
          : p.radius_mm * 2;
      topZ = targetNode.kind.origin_mm.z + h;
    } else if (targetNode.kind.node_type === 'extrude_feature') {
      topZ = targetNode.kind.depth_mm;
    }
    const target: TopoRef = {
      feature_id: targetNode.id,
      kind: 'face',
      role: 'top_cap',
      local_index: 1,
      signature_hash: 0,
    };
    return {
      plane_type: 'planar_face',
      target,
      origin_mm: { x: ox, y: oy, z: topZ },
      normal: [0, 0, 1],
    };
  }

  private setSketchPlaneFromPickedFace(): void {
    if (!this.sketchEditor) return;
    const fromPick = this.lastPickHit ? this.buildPlaneFromPickHit(this.lastPickHit) : null;
    const plane = fromPick ?? this.resolveFallbackTopCapPlane();
    if (!plane || plane.plane_type !== 'planar_face') {
      this.logMessage(
        this.locale === 'id'
          ? 'Pilih muka solid di mode 3D terlebih dahulu untuk bidang TopoRef.'
          : 'Pick a 3D solid face first for TopoRef sketch plane.',
      );
      return;
    }
    this.sketchEditor.setPlane(plane);
    this.refreshRibbon();
    this.updateViewportHud();
    this.logMessage(
      `Sketch plane → PlanarFace TopoRef (${plane.target.role} #${plane.target.local_index}, z=${plane.origin_mm.z.toFixed(1)} mm)`,
    );
  }

  private async openFaceSketchMode(): Promise<void> {
    if (!this.sketchEditor) return;
    let plane = this.lastPickHit ? this.buildPlaneFromPickHit(this.lastPickHit) : null;
    if (!plane) {
      try {
        const res = await draftenApi.pick3d([0, 0, 500], [0, 0, -1]);
        if (res.hit) {
          this.lastPickHit = res.hit;
          plane = this.buildPlaneFromPickHit(res.hit);
        }
      } catch {
        /* fallback below */
      }
    }
    if (!plane) {
      plane = this.resolveFallbackTopCapPlane();
    }
    if (!plane || plane.plane_type !== 'planar_face') {
      this.logMessage(
        this.locale === 'id'
          ? 'Buat solid 3D terlebih dahulu sebelum membuat sketsa di atas muka.'
          : 'Create a 3D solid first before sketching on a face.',
      );
      return;
    }
    this.sketchEditor.loadSketch(createEmptyPlaneSketch(plane), null);
    this.sketchEditor.setTool('circle');
    await this.setViewportMode('sketch');
    this.logMessage(
      `PlanarFace Sketch (${plane.target.role} @ z=${plane.origin_mm.z.toFixed(1)} mm) — gambar profil lalu Simpan DAG`,
    );
  }

  private async addExtrudeFromLatestSketch(
    op: ExtrudeOp,
    depthOverrideMm?: number,
    source = 'ui',
  ): Promise<void> {
    if (this.viewportMode === 'sketch' && this.sketchEditor) {
      const loops =
        this.sketchEditor.lastReport?.closed_loops ?? this.sketchEditor.sketch.closed_loops ?? [];
      if (loops.length > 0 && !this.sketchEditor.editingFeatureId) {
        await this.saveCurrentSketchToDag();
      }
    }
    const skNode = this.findLatestSketchNode();
    if (!skNode || skNode.kind.node_type !== 'sketch_feature') {
      this.logMessage(
        this.locale === 'id'
          ? 'Simpan Sketsa 2D dengan profil tertutup terlebih dahulu sebelum Extrude.'
          : 'Save a 2D Sketch with at least one closed loop before Extrude.',
      );
      return;
    }

    const activeSolids = this.getActiveSolidNodes();
    const skPlane = skNode.kind.sketch.plane;
    let targetSolid: string | null = null;
    if (op === 'cut') {
      if (skPlane.plane_type === 'planar_face') {
        const ownerId = skPlane.target.feature_id;
        const matchOwner = activeSolids.find((s) => s.id === ownerId);
        targetSolid = matchOwner ? matchOwner.id : (activeSolids[activeSolids.length - 1]?.id ?? null);
      } else {
        targetSolid = activeSolids[activeSolids.length - 1]?.id ?? null;
      }
      if (!targetSolid) {
        this.logMessage(
          this.locale === 'id'
            ? 'Extrude Cut membutuhkan solid aktif sebagai target pemotongan.'
            : 'Extrude Cut requires an active target solid.',
        );
        return;
      }
    }

    const depthMm = depthOverrideMm ?? (op === 'cut' ? 20 : 18);
    const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
    const name = op === 'cut' ? `Cut ${count + 1}` : `Extrude ${count + 1}`;
    try {
      const next = await draftenApi.addExtrudeFeature(
        {
          name,
          sketch_node: skNode.id,
          loop_index: 0,
          depth_mm: depthMm,
          op,
          target_solid: targetSolid,
          color: [88, 138, 206, 255],
        },
        source,
      );
      this.dockTab = 'features';
      this.applyServerState(next);
      await this.setViewportMode('3d');
      this.logMessage(`+ ${name} (${depthMm.toFixed(1)} mm) via CommandBus (DRFM)`);
    } catch (err) {
      this.logMessage(`Extrude error: ${String(err)}`);
    }
  }

  private async addRevolveFromLatestSketch(angleDeg = 360, source = 'ui'): Promise<void> {
    if (this.viewportMode === 'sketch' && this.sketchEditor) {
      const loops =
        this.sketchEditor.lastReport?.closed_loops ?? this.sketchEditor.sketch.closed_loops ?? [];
      if (loops.length > 0 && !this.sketchEditor.editingFeatureId) {
        await this.saveCurrentSketchToDag();
      }
    }
    const skNode = this.findLatestSketchNode();
    if (!skNode || skNode.kind.node_type !== 'sketch_feature') {
      this.logMessage(
        this.locale === 'id'
          ? 'Simpan Sketsa 2D dengan profil tertutup terlebih dahulu sebelum Revolve.'
          : 'Save a 2D Sketch with a closed profile before Revolve.',
      );
      return;
    }
    const pts = skNode.kind.sketch.points;
    let minX = Infinity;
    let maxX = -Infinity;
    for (const p of pts) {
      minX = Math.min(minX, p.x);
      maxX = Math.max(maxX, p.x);
    }
    // Also check circle extents so centered circles do not intersect the revolution axis
    for (const c of skNode.kind.sketch.circles) {
      const cp = pts.find((p) => p.id === c.center);
      if (cp) {
        minX = Math.min(minX, cp.x - c.radius_mm);
        maxX = Math.max(maxX, cp.x + c.radius_mm);
      }
    }
    const axis: RevolveAxis =
      minX <= 0.1 && maxX >= -0.1
        ? {
            axis_type: 'custom',
            origin_mm: { x: (Number.isFinite(minX) ? minX : -30) - 12, y: 0, z: 0 },
            direction: [0, 1, 0],
          }
        : { axis_type: 'sketch_y' };

    const angleRad = (Math.max(5, Math.min(360, angleDeg)) * Math.PI) / 180;
    const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
    const name = `Revolve ${count + 1}`;
    try {
      const next = await draftenApi.addRevolveFeature(
        {
          name,
          sketch_node: skNode.id,
          loop_index: 0,
          axis,
          angle_rad: angleRad,
          color: [72, 152, 186, 255],
        },
        source,
      );
      this.dockTab = 'features';
      this.applyServerState(next);
      await this.setViewportMode('3d');
      this.logMessage(`+ ${name} (${angleDeg}°) via CommandBus (DRFM)`);
    } catch (err) {
      this.logMessage(`Revolve error: ${String(err)}`);
    }
  }

  private async addBooleanOnLatestSolids(kind: BooleanKind, source = 'ui'): Promise<void> {
    const active = this.getActiveSolidNodes();
    if (active.length < 2) {
      this.logMessage(
        this.locale === 'id'
          ? 'Boolean membutuhkan minimal 2 body solid aktif di pohon Fitur.'
          : 'Boolean operation requires at least 2 active solid bodies.',
      );
      return;
    }
    const base = active[active.length - 2];
    const tool = active[active.length - 1];
    const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
    const label =
      kind === 'union' ? 'Union' : kind === 'subtract' ? 'Subtract' : 'Intersect';
    try {
      const next = await draftenApi.addBooleanFeature(
        {
          name: `${label} ${count + 1}`,
          kind,
          base_solid: base.id,
          tool_solid: tool.id,
        },
        source,
      );
      this.dockTab = 'features';
      this.applyServerState(next);
      await this.setViewportMode('3d');
      this.logMessage(`+ Boolean ${label} (${base.name} ∘ ${tool.name}) via CommandBus`);
    } catch (err) {
      this.logMessage(`Boolean error: ${String(err)}`);
    }
  }

  private async addEdgeModifyOnLatestSolid(
    mode: 'fillet' | 'chamfer',
    sizeMm = 3.0,
    source = 'ui',
  ): Promise<void> {
    const active = this.getActiveSolidNodes();
    if (active.length === 0) {
      this.logMessage(
        this.locale === 'id'
          ? 'Tambahkan solid bertepi tajam terlebih dahulu sebelum Fillet/Chamfer.'
          : 'Create a sharp-edged solid first before Fillet/Chamfer.',
      );
      return;
    }
    const target = active[active.length - 1];
    const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
    const name =
      mode === 'fillet'
        ? `Fillet R${sizeMm.toFixed(1)} (${count + 1})`
        : `Chamfer ${sizeMm.toFixed(1)} (${count + 1})`;
    const edgeRef: TopoRef = {
      feature_id: target.id,
      kind: 'edge',
      role: 'corner_edge',
      local_index: 0,
      signature_hash: 0,
    };
    try {
      const next = await draftenApi.addEdgeModifyFeature(
        {
          name,
          target_solid: target.id,
          target_edges: [edgeRef],
          spec:
            mode === 'fillet'
              ? { modify_type: 'fillet', radius_mm: sizeMm, segments: 10 }
              : { modify_type: 'chamfer', distance_mm: sizeMm },
        },
        source,
      );
      this.dockTab = 'features';
      this.applyServerState(next);
      await this.setViewportMode('3d');
      this.logMessage(`+ ${name} via CommandBus (TopoRef Anti-TNP)`);
    } catch (err) {
      this.logMessage(`${mode} error: ${String(err)}`);
    }
  }

  private async bumpExtrudeDepth(id: string): Promise<void> {
    const node = this.state?.document.feature_dag?.nodes[id];
    if (!node || node.kind.node_type !== 'extrude_feature') return;
    try {
      const next = await draftenApi.updateExtrudeFeature(id, node.kind.depth_mm + 5);
      this.applyServerState(next);
      await this.syncMesh3dBinary();
      this.logMessage(`DAG incremental extrude update: ${node.name}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async saveCurrentSketchToDag(): Promise<void> {
    if (!this.sketchEditor) return;
    const sk = this.sketchEditor.sketch;
    try {
      const existingId = this.sketchEditor.editingFeatureId;
      const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
      const next = existingId
        ? await draftenApi.updateSketchFeature(existingId, sk)
        : await draftenApi.addSketchFeature(`Sketsa ${count + 1}`, sk);
      this.dockTab = 'features';
      this.applyServerState(next);
      this.logMessage(
        existingId
          ? 'Updated SketchFeature via CommandBus (Undo ready)'
          : `Saved SketchFeature (${sk.plane.plane_type.toUpperCase()}) via CommandBus`,
      );
    } catch (err) {
      this.logMessage(`Save sketch error: ${String(err)}`);
    }
  }

  private async addSolid(shape: 'Box' | 'Cylinder' | 'Sphere' | 'Cone'): Promise<void> {
    const existing = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
    const slots: Array<[number, number]> = [
      [-26, -20],
      [26, -20],
      [-26, 22],
      [26, 22],
    ];
    const [ox, oy] = slots[existing % slots.length];
    const layerZ = Math.floor(existing / slots.length) * 32;
    let primitive: PrimitiveSpec;
    let color: [number, number, number, number];
    if (shape === 'Box') {
      primitive = { shape: 'box', width_mm: 28, depth_mm: 22, height_mm: 18 };
      color = [88, 138, 206, 255];
    } else if (shape === 'Cylinder') {
      primitive = { shape: 'cylinder', radius_mm: 11, height_mm: 28, segments: 32 };
      color = [66, 165, 138, 255];
    } else if (shape === 'Sphere') {
      primitive = { shape: 'sphere', radius_mm: 12, rings: 16, segments: 32 };
      color = [212, 132, 82, 255];
    } else {
      primitive = { shape: 'cone', base_radius_mm: 13, top_radius_mm: 3, height_mm: 26, segments: 32 };
      color = [148, 112, 198, 255];
    }
    try {
      const next = await draftenApi.addSolidPrimitive(
        `${shape} ${existing + 1}`,
        primitive,
        { x: ox, y: oy, z: layerZ + (shape === 'Sphere' ? 12 : 0) },
        color,
      );
      this.dockTab = 'features';
      this.applyServerState(next);
      await this.setViewportMode('3d');
      this.logMessage(`+ 3D ${shape} (${existing + 1}) via CommandBus (DRFM)`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async bumpSolidDimension(id: string): Promise<void> {
    const node = this.state?.document.feature_dag?.nodes[id];
    if (!node || node.kind.node_type !== 'solid_primitive') return;
    const p = node.kind.primitive;
    let updated: PrimitiveSpec;
    if (p.shape === 'box') updated = { ...p, height_mm: p.height_mm + 10 };
    else if (p.shape === 'cylinder') updated = { ...p, height_mm: p.height_mm + 10 };
    else if (p.shape === 'sphere') updated = { ...p, radius_mm: p.radius_mm + 5 };
    else updated = { ...p, height_mm: p.height_mm + 10 };
    try {
      const next = await draftenApi.updateSolidPrimitive(id, updated, node.kind.origin_mm);
      this.applyServerState(next);
      await this.syncMesh3dBinary();
      this.logMessage(`DAG incremental update: ${node.name}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async deleteFeature(id: string): Promise<void> {
    try {
      const next = await draftenApi.deleteFeature(id);
      this.applyServerState(next);
      await this.syncMesh3dBinary();
      this.logMessage('Deleted 3D feature (Undo ready)');
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async runSolverCheck(mode: 'under' | 'fully' | 'over' | 'conflicting'): Promise<void> {
    try {
      const res = await draftenApi.solveSketchDemo(mode);
      this.lastSolverDemo = res;
      this.dockTab = 'features';
      this.refreshDocks();
      const st = res.result.status;
      const summary =
        st.status === 'conflicting'
          ? `Conflicting (residual=${st.max_residual.toFixed(3)} mm, ids=[${st.conflicting_constraints.join(',')}])`
          : st.status === 'under_constrained'
            ? `UnderConstrained (DOF=${st.dof})`
            : st.status === 'over_constrained'
              ? `OverConstrained (redundant=${st.redundant})`
              : 'FullyConstrained';
      this.logMessage(`dc-solver [${mode}]: ${summary}`);
    } catch (err) {
      this.logMessage(`Solver error: ${String(err)}`);
    }
  }

  private toggleIconColors(): void {
    this.iconColors = !this.iconColors;
    document.documentElement.dataset.icons = this.iconColors ? 'color' : 'mono';
    localStorage.setItem(STORAGE_ICONS_KEY, this.iconColors ? 'color' : 'mono');
    this.refreshRibbon();
  }

  private async commitLine(x1: number, y1: number, x2: number, y2: number, source: string) {
    try {
      const next = await draftenApi.addLine2D(x1, y1, x2, y2, source);
      this.applyServerState(next);
      this.logMessage(`+ Line (${x1.toFixed(1)}, ${y1.toFixed(1)}) → (${x2.toFixed(1)}, ${y2.toFixed(1)})`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async commitCircle(cx: number, cy: number, r: number, source: string) {
    try {
      const next = await draftenApi.addCircle2D(cx, cy, r, source);
      this.applyServerState(next);
      this.logMessage(`+ Circle (${cx.toFixed(1)}, ${cy.toFixed(1)}) r=${r.toFixed(1)} mm`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async commitEntity(kind: Record<string, unknown>, label: string, source: string) {
    try {
      const next = await draftenApi.addEntity2D(kind, label, source);
      this.applyServerState(next);
      this.logMessage(`+ ${label}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async handleModifyClick(entityId: string | null, worldPt: { x: number; y: number }) {
    const resetModify = () => {
      this.pendingEntityId = null;
      this.modifyAnchor = null;
      this.viewport?.setSecondaryEntity(null);
      this.refreshPreviewAndHint();
    };

    try {
      if (!this.pendingEntityId) {
        if (!entityId) {
          this.logMessage(this.locale === 'id' ? 'Klik tepat pada objek terlebih dahulu.' : 'Click directly on an entity first.');
          return;
        }
        this.pendingEntityId = entityId;
        this.modifyAnchor = { x: worldPt.x, y: worldPt.y };
        this.selectedEntityId = entityId;
        this.viewport?.setSelectedEntity(entityId);
        this.viewport?.setSecondaryEntity(entityId);
        this.refreshDocks();
        this.refreshPreviewAndHint();
        this.logMessage(this.getToolHint());
        return;
      }

      const firstId = this.pendingEntityId;
      const anchor = this.modifyAnchor ?? worldPt;

      switch (this.activeTool) {
        case 'move': {
          const dx = worldPt.x - anchor.x;
          const dy = worldPt.y - anchor.y;
          const next = await draftenApi.moveEntity(firstId, dx, dy, 'ui');
          this.applyServerState(next);
          this.logMessage(`Move (${dx.toFixed(1)}, ${dy.toFixed(1)}) mm`);
          break;
        }
        case 'copy': {
          const dx = worldPt.x - anchor.x;
          const dy = worldPt.y - anchor.y;
          const next = await draftenApi.copyEntity(firstId, dx, dy, 'ui');
          this.applyServerState(next);
          this.logMessage(`Copy (${dx.toFixed(1)}, ${dy.toFixed(1)}) mm`);
          break;
        }
        case 'rotate': {
          const next = await draftenApi.rotateEntity(firstId, worldPt, Math.PI / 2, 'ui');
          this.applyServerState(next);
          this.logMessage(`Rotate +90° @ (${worldPt.x.toFixed(1)}, ${worldPt.y.toFixed(1)})`);
          break;
        }
        case 'scale': {
          const next = await draftenApi.scaleEntity(firstId, worldPt, 1.25, 'ui');
          this.applyServerState(next);
          this.logMessage(`Scale ×1.25 @ (${worldPt.x.toFixed(1)}, ${worldPt.y.toFixed(1)})`);
          break;
        }
        case 'mirror': {
          const next = await draftenApi.mirrorEntity(
            firstId,
            { x: worldPt.x, y: worldPt.y - 50 },
            { x: worldPt.x, y: worldPt.y + 50 },
            true,
            'ui',
          );
          this.applyServerState(next);
          this.logMessage(`Mirror X=${worldPt.x.toFixed(1)} mm`);
          break;
        }
        case 'offset': {
          const next = await draftenApi.offsetEntity(firstId, 10, worldPt, 'ui');
          this.applyServerState(next);
          this.logMessage('Offset 10.0 mm');
          break;
        }
        case 'trim': {
          if (!entityId || entityId === firstId) {
            this.logMessage(this.locale === 'id' ? 'Pilih garis pemotong yang berbeda.' : 'Pick a different cutting line.');
            return;
          }
          const next = await draftenApi.trimEntity(firstId, entityId, anchor, 'ui');
          this.applyServerState(next);
          this.logMessage('Trim executed via Command Bus');
          break;
        }
        case 'extend': {
          if (!entityId || entityId === firstId) {
            this.logMessage(this.locale === 'id' ? 'Pilih garis batas yang berbeda.' : 'Pick a different boundary line.');
            return;
          }
          const next = await draftenApi.extendEntity(firstId, entityId, anchor, 'ui');
          this.applyServerState(next);
          this.logMessage('Extend executed via Command Bus');
          break;
        }
        case 'fillet': {
          if (!entityId || entityId === firstId) {
            this.logMessage(this.locale === 'id' ? 'Pilih garis kedua yang berbeda.' : 'Pick a different second line.');
            return;
          }
          const next = await draftenApi.filletLines(firstId, entityId, 10, 'ui');
          this.applyServerState(next);
          this.logMessage('Fillet R=10.0 mm executed');
          break;
        }
        case 'chamfer': {
          if (!entityId || entityId === firstId) {
            this.logMessage(this.locale === 'id' ? 'Pilih garis kedua yang berbeda.' : 'Pick a different second line.');
            return;
          }
          const next = await draftenApi.chamferLines(firstId, entityId, 10, 10, 'ui');
          this.applyServerState(next);
          this.logMessage('Chamfer 10×10 mm executed');
          break;
        }
      }
      resetModify();
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
      resetModify();
    }
  }

  private async deleteEntity(id: string) {
    try {
      const next = await draftenApi.deleteEntity(id);
      if (this.selectedEntityId === id) this.selectedEntityId = null;
      this.applyServerState(next);
      this.logMessage(`- Deleted entity ${id.slice(0, 8)}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async doUndo() {
    try {
      const res = await draftenApi.undo();
      this.applyServerState(res.state);
      this.logMessage(`${this.t().msgUndone} ${res.undone}`);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async doRedo() {
    try {
      const res = await draftenApi.redo();
      this.applyServerState(res.state);
      this.logMessage(`${this.t().msgRedone} ${res.redone}`);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async startPreview() {
    try {
      const next = await draftenApi.beginPreview('Stage 2A Preview', 'ui');
      this.applyServerState(next);
      this.logMessage(this.t().msgPreviewStarted);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async acceptPreview() {
    try {
      const res = await draftenApi.acceptPreview();
      this.applyServerState(res.state);
      this.logMessage(`${this.t().msgPreviewAccepted} (${res.accepted})`);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async cancelPreview() {
    try {
      const next = await draftenApi.cancelPreview();
      this.applyServerState(next);
      this.logMessage(this.t().msgPreviewCancelled);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async newDoc() {
    try {
      const next = await draftenApi.newDocument(
        this.locale === 'id' ? 'Gambar Baru' : 'Untitled Drawing',
      );
      this.selectedEntityId = null;
      this.pendingEntityId = null;
      this.modifyAnchor = null;
      this.viewport?.setSecondaryEntity(null);
      this.applyServerState(next);
      this.logMessage('New .drf document initialized.');
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async saveFile(customPath?: string) {
    try {
      if (customPath) {
        const res = await draftenApi.saveDrf(customPath);
        this.applyServerState(res.state);
        this.logMessage(`${this.t().msgSaved} ${res.saved_path}`);
        return;
      }
      if (isTauriRuntime()) {
        const defaultName =
          this.state?.current_file_path ??
          `${(this.state?.document.metadata.title ?? 'draften_drawing').replace(/[^\w.-]+/g, '_')}.drf`;
        const picked = await saveNativeFileDialog(defaultName, [
          { name: 'Draften Drawing', extensions: ['drf'] },
        ]);
        if (!picked) return;
        const target = picked.toLowerCase().endsWith('.drf') ? picked : `${picked}.drf`;
        const res = await draftenApi.saveDrf(target);
        this.applyServerState(res.state);
        this.logMessage(`${this.t().msgSaved} ${res.saved_path}`);
        return;
      }
      // Browser/dev fallback: download real .drf bundle via Blob
      const res = await draftenApi.saveDrfBytes();
      const baseName = `${(this.state?.document.metadata.title ?? 'draften_drawing').replace(/[^\w.-]+/g, '_')}.drf`;
      this.downloadBase64(res.bytes_base64, baseName, 'application/zip');
      this.logMessage(`${this.t().msgSaved} ${baseName} (${res.bytes_written} B)`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async openFileWithDialog() {
    try {
      if (isTauriRuntime()) {
        const picked = await openNativeFileDialog([
          { name: 'Draften Drawing', extensions: ['drf'] },
        ]);
        if (!picked) return;
        await this.loadFile(picked);
        return;
      }
      const file = await this.pickBrowserFile('.drf');
      if (!file) return;
      const b64 = await this.fileToBase64(file);
      const res = await draftenApi.loadDrfBytes(file.name, b64);
      this.applyServerState(res.state);
      const mig =
        res.migrated_from_version !== null
          ? ` (${this.t().msgMigrated} v${res.migrated_from_version}→v1)`
          : '';
      this.logMessage(`${this.t().msgLoaded} ${res.state.document.metadata.title}${mig}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private pickBrowserFile(accept: string): Promise<File | null> {
    return new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = accept;
      input.style.display = 'none';
      input.addEventListener('change', () => {
        const file = input.files?.[0] ?? null;
        input.remove();
        resolve(file);
      });
      input.addEventListener('cancel', () => {
        input.remove();
        resolve(null);
      });
      document.body.appendChild(input);
      input.click();
    });
  }

  private async fileToBase64(file: File): Promise<string> {
    const buf = new Uint8Array(await file.arrayBuffer());
    let binary = '';
    const chunk = 0x8000;
    for (let i = 0; i < buf.length; i += chunk) {
      binary += String.fromCharCode(...buf.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  private downloadBase64(base64: string, filename: string, mime: string): void {
    const bin = atob(base64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i += 1) {
      bytes[i] = bin.charCodeAt(i);
    }
    const blob = new Blob([bytes], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    a.click();
    URL.revokeObjectURL(url);
  }

  private async loadFile(path: string) {
    try {
      const res = await draftenApi.loadDrf(path);
      this.applyServerState(res.state);
      const mig =
        res.migrated_from_version !== null
          ? ` (${this.t().msgMigrated} v${res.migrated_from_version}→v1)`
          : '';
      this.logMessage(`${this.t().msgLoaded} ${res.state.document.metadata.title}${mig}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async setDisplayUnit(unit: DisplayUnit) {
    try {
      const next = await draftenApi.setDisplayUnit(unit);
      this.applyServerState(next);
      this.logMessage(`Unit → ${unit} (internal geometry unchanged: mm)`);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async setPaper(size: PaperSize) {
    try {
      const orient = this.state?.document.metadata.paper_orientation ?? 'landscape';
      const next = await draftenApi.setPaper(size, orient);
      this.applyServerState(next);
      this.logMessage(`Paper → ${size}`);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async setProjection(angle: ProjectionAngle) {
    try {
      const next = await draftenApi.setProjection(angle);
      this.applyServerState(next);
      this.logMessage(`Projection → ${angle}`);
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private parsePt(token: string | undefined): { x: number; y: number } | null {
    if (!token) return null;
    const nums = token.split(',').map(Number);
    if (nums.length !== 2 || !nums.every(Number.isFinite)) return null;
    return { x: nums[0], y: nums[1] };
  }

  private resolveEntityId(ref: string | undefined): string | null {
    if (!ref) return null;
    const list = Object.keys(this.state?.document.entities ?? {});
    if (list.length === 0) return null;
    if (ref === 'last') return list[list.length - 1];
    if (ref.startsWith('#')) {
      const idx = Number(ref.slice(1)) - 1;
      if (Number.isInteger(idx) && idx >= 0 && idx < list.length) return list[idx];
    }
    const match = list.find((id) => id === ref || id.startsWith(ref));
    return match ?? null;
  }

  private async runCliCommand(raw: string): Promise<void> {
    const parts = raw.trim().split(/\s+/);
    const cmd = parts[0]?.toLowerCase() ?? '';

    try {
      if ((cmd === 'line' || cmd === 'garis') && parts.length >= 3) {
        const p1 = this.parsePt(parts[1]);
        const p2 = this.parsePt(parts[2]);
        if (p1 && p2) {
          await this.commitLine(p1.x, p1.y, p2.x, p2.y, 'cli');
          return;
        }
      }
      if ((cmd === 'polyline' || cmd === 'poly' || cmd === 'pl') && parts.length >= 3) {
        const closed = parts[parts.length - 1].toLowerCase() === 'close' || parts[parts.length - 1].toLowerCase() === 'c';
        const ptTokens = closed ? parts.slice(1, -1) : parts.slice(1);
        const pts = ptTokens.map((tok) => this.parsePt(tok)).filter((p): p is { x: number; y: number } => Boolean(p));
        if (pts.length >= 2) {
          await this.commitEntity({ type: 'polyline2_d', points: pts, closed }, `Polyline (${pts.length} pts)`, 'cli');
          return;
        }
      }
      if ((cmd === 'circle' || cmd === 'lingkaran') && parts.length >= 3) {
        const c = this.parsePt(parts[1]);
        const r = Number(parts[2]);
        if (c && Number.isFinite(r) && r > 0) {
          await this.commitCircle(c.x, c.y, r, 'cli');
          return;
        }
      }
      if ((cmd === 'arc' || cmd === 'busur') && parts.length >= 5) {
        const c = this.parsePt(parts[1]);
        const r = Number(parts[2]);
        const a0 = (Number(parts[3]) * Math.PI) / 180;
        const a1 = (Number(parts[4]) * Math.PI) / 180;
        if (c && [r, a0, a1].every(Number.isFinite) && r > 0) {
          await this.commitEntity(
            { type: 'arc2_d', center: c, radius_mm: r, start_angle_rad: a0, end_angle_rad: a1 },
            `Arc R=${r.toFixed(1)}`,
            'cli',
          );
          return;
        }
      }
      if ((cmd === 'ellipse' || cmd === 'elips') && parts.length >= 4) {
        const c = this.parsePt(parts[1]);
        const rx = Number(parts[2]);
        const ry = Number(parts[3]);
        const rot = parts[4] ? (Number(parts[4]) * Math.PI) / 180 : 0;
        if (c && [rx, ry, rot].every(Number.isFinite) && rx > 0 && ry > 0) {
          await this.commitEntity(
            { type: 'ellipse2_d', center: c, rx_mm: rx, ry_mm: ry, rotation_rad: rot },
            `Ellipse ${rx.toFixed(0)}×${ry.toFixed(0)}`,
            'cli',
          );
          return;
        }
      }
      if ((cmd === 'polygon' || cmd === 'poligon' || cmd === 'pol') && parts.length >= 4) {
        const c = this.parsePt(parts[1]);
        const r = Number(parts[2]);
        const sides = Math.round(Number(parts[3]));
        const rot = parts[4] ? (Number(parts[4]) * Math.PI) / 180 : 0;
        if (c && [r, sides, rot].every(Number.isFinite) && r > 0 && sides >= 3 && sides <= 256) {
          await this.commitEntity(
            { type: 'polygon2_d', center: c, radius_mm: r, sides, rotation_rad: rot },
            `Polygon ${sides}-sisi R=${r.toFixed(0)}`,
            'cli',
          );
          return;
        }
      }
      if ((cmd === 'spline' || cmd === 'spl') && parts.length >= 3) {
        const closed = parts[parts.length - 1].toLowerCase() === 'close' || parts[parts.length - 1].toLowerCase() === 'c';
        const ptTokens = closed ? parts.slice(1, -1) : parts.slice(1);
        const pts = ptTokens.map((tok) => this.parsePt(tok)).filter((p): p is { x: number; y: number } => Boolean(p));
        if (pts.length >= 2) {
          await this.commitEntity({ type: 'spline2_d', control_points: pts, closed }, `Spline (${pts.length} ctrl)`, 'cli');
          return;
        }
      }
      if ((cmd === 'move' || cmd === 'geser') && parts.length >= 3) {
        const id = this.resolveEntityId(parts[1]);
        const delta = this.parsePt(parts[2]);
        if (id && delta) {
          const next = await draftenApi.moveEntity(id, delta.x, delta.y, 'cli');
          this.applyServerState(next);
          this.logMessage(`Move ${id.slice(0, 8)} by (${delta.x}, ${delta.y}) mm`);
          return;
        }
      }
      if ((cmd === 'copy' || cmd === 'salin') && parts.length >= 3) {
        const id = this.resolveEntityId(parts[1]);
        const delta = this.parsePt(parts[2]);
        if (id && delta) {
          const next = await draftenApi.copyEntity(id, delta.x, delta.y, 'cli');
          this.applyServerState(next);
          this.logMessage(`Copy ${id.slice(0, 8)} by (${delta.x}, ${delta.y}) mm`);
          return;
        }
      }
      if ((cmd === 'rotate' || cmd === 'putar') && parts.length >= 4) {
        const id = this.resolveEntityId(parts[1]);
        const pivot = this.parsePt(parts[2]);
        const deg = Number(parts[3]);
        if (id && pivot && Number.isFinite(deg)) {
          const next = await draftenApi.rotateEntity(id, pivot, (deg * Math.PI) / 180, 'cli');
          this.applyServerState(next);
          this.logMessage(`Rotate ${id.slice(0, 8)} by ${deg}°`);
          return;
        }
      }
      if ((cmd === 'scale' || cmd === 'skala') && parts.length >= 4) {
        const id = this.resolveEntityId(parts[1]);
        const pivot = this.parsePt(parts[2]);
        const factor = Number(parts[3]);
        if (id && pivot && Number.isFinite(factor) && factor > 0) {
          const next = await draftenApi.scaleEntity(id, pivot, factor, 'cli');
          this.applyServerState(next);
          this.logMessage(`Scale ${id.slice(0, 8)} ×${factor}`);
          return;
        }
      }
      if ((cmd === 'mirror' || cmd === 'cermin') && parts.length >= 4) {
        const id = this.resolveEntityId(parts[1]);
        const a = this.parsePt(parts[2]);
        const b = this.parsePt(parts[3]);
        const keep = parts[4]?.toLowerCase() !== 'move';
        if (id && a && b) {
          const next = await draftenApi.mirrorEntity(id, a, b, keep, 'cli');
          this.applyServerState(next);
          this.logMessage(`Mirror ${id.slice(0, 8)}`);
          return;
        }
      }
      if (cmd === 'offset' && parts.length >= 4) {
        const id = this.resolveEntityId(parts[1]);
        const dist = Number(parts[2]);
        const side = this.parsePt(parts[3]);
        if (id && side && Number.isFinite(dist) && dist > 0) {
          const next = await draftenApi.offsetEntity(id, dist, side, 'cli');
          this.applyServerState(next);
          this.logMessage(`Offset ${id.slice(0, 8)} by ${dist} mm`);
          return;
        }
      }
      if (cmd === 'trim' && parts.length >= 4) {
        const target = this.resolveEntityId(parts[1]);
        const cutter = this.resolveEntityId(parts[2]);
        const click = this.parsePt(parts[3]);
        if (target && cutter && click) {
          const next = await draftenApi.trimEntity(target, cutter, click, 'cli');
          this.applyServerState(next);
          this.logMessage(`Trim ${target.slice(0, 8)} by ${cutter.slice(0, 8)}`);
          return;
        }
      }
      if (cmd === 'extend' && parts.length >= 4) {
        const target = this.resolveEntityId(parts[1]);
        const bound = this.resolveEntityId(parts[2]);
        const click = this.parsePt(parts[3]);
        if (target && bound && click) {
          const next = await draftenApi.extendEntity(target, bound, click, 'cli');
          this.applyServerState(next);
          this.logMessage(`Extend ${target.slice(0, 8)} to ${bound.slice(0, 8)}`);
          return;
        }
      }
      if (cmd === 'fillet' && parts.length >= 4) {
        const a = this.resolveEntityId(parts[1]);
        const b = this.resolveEntityId(parts[2]);
        const r = Number(parts[3]);
        if (a && b && Number.isFinite(r) && r > 0) {
          const next = await draftenApi.filletLines(a, b, r, 'cli');
          this.applyServerState(next);
          this.logMessage(`Fillet R=${r} mm`);
          return;
        }
      }
      if (cmd === 'chamfer' && parts.length >= 4) {
        const a = this.resolveEntityId(parts[1]);
        const b = this.resolveEntityId(parts[2]);
        const d1 = Number(parts[3]);
        const d2 = parts[4] !== undefined ? Number(parts[4]) : d1;
        if (a && b && Number.isFinite(d1) && Number.isFinite(d2) && d1 > 0 && d2 > 0) {
          const next = await draftenApi.chamferLines(a, b, d1, d2, 'cli');
          this.applyServerState(next);
          this.logMessage(`Chamfer ${d1}×${d2} mm`);
          return;
        }
      }
      if (cmd === 'layer') {
        const sub = parts[1]?.toLowerCase();
        if (sub === 'add' && parts[2]) {
          const hex = parts[3] && parts[3].startsWith('#') ? parts[3] : '#2563eb';
          const lw = parts[4] && Number.isFinite(Number(parts[4])) ? Number(parts[4]) : 0.25;
          const lt = (parts[5] as LineType | undefined) ?? 'continuous';
          await this.createLayer(parts[2], hex, lw, lt);
          return;
        }
        if (sub === 'use' && parts[2]) {
          const id = this.resolveLayerIdByName(parts[2]);
          if (id) {
            await this.setActiveLayer(id);
            return;
          }
        }
        if ((sub === 'hide' || sub === 'show') && parts[2]) {
          const id = this.resolveLayerIdByName(parts[2]);
          if (id) {
            await this.updateLayer(id, { visible: sub === 'show' });
            return;
          }
        }
        if ((sub === 'lock' || sub === 'unlock') && parts[2]) {
          const id = this.resolveLayerIdByName(parts[2]);
          if (id) {
            await this.updateLayer(id, { locked: sub === 'lock' });
            return;
          }
        }
      }
      if (cmd === 'dim' && parts.length >= 3) {
        const p1 = this.parsePt(parts[1]);
        const p2 = this.parsePt(parts[2]);
        const off = parts[3] !== undefined && Number.isFinite(Number(parts[3])) ? Number(parts[3]) : 16;
        if (p1 && p2) {
          await this.commitEntity(
            { type: 'dimension_linear', p1, p2, offset_mm: off },
            `Dim Linear (${off} mm)`,
            'cli',
          );
          return;
        }
      }
      if ((cmd === 'dimr' || cmd === 'dimd') && parts.length >= 3) {
        const c = this.parsePt(parts[1]);
        const r = Number(parts[2]);
        const angDeg = parts[3] !== undefined && Number.isFinite(Number(parts[3])) ? Number(parts[3]) : 35;
        if (c && Number.isFinite(r) && r > 0) {
          const isDia = cmd === 'dimd';
          await this.commitEntity(
            {
              type: 'dimension_radius',
              center: c,
              radius_mm: r,
              angle_rad: (angDeg * Math.PI) / 180,
              is_diameter: isDia,
            },
            `${isDia ? 'Ø' : 'R'}${isDia ? r * 2 : r}`,
            'cli',
          );
          return;
        }
      }
      if (cmd === 'dima' && parts.length >= 4) {
        const v = this.parsePt(parts[1]);
        const p1 = this.parsePt(parts[2]);
        const p2 = this.parsePt(parts[3]);
        const r = parts[4] !== undefined && Number.isFinite(Number(parts[4])) ? Number(parts[4]) : 22;
        if (v && p1 && p2 && r > 0) {
          await this.commitEntity(
            { type: 'dimension_angular', vertex: v, p1, p2, radius_mm: r },
            `Dim Sudut R=${r}`,
            'cli',
          );
          return;
        }
      }
      if (cmd === 'text' && parts.length >= 4) {
        const pos = this.parsePt(parts[1]);
        const h = Number(parts[2]);
        const txt = parts.slice(3).join(' ').trim();
        if (pos && Number.isFinite(h) && h > 0 && txt) {
          await this.commitEntity(
            { type: 'text2_d', position: pos, text: txt, height_mm: h, rotation_rad: 0 },
            `Text: ${txt}`,
            'cli',
          );
          return;
        }
      }
      if (cmd === 'leader' && parts.length >= 4) {
        const p1 = this.parsePt(parts[1]);
        const p2 = this.parsePt(parts[2]);
        const txt = parts.slice(3).join(' ').trim();
        if (p1 && p2 && txt) {
          await this.commitEntity(
            { type: 'leader2_d', points: [p1, p2], text: txt, height_mm: 4.0 },
            `Leader: ${txt}`,
            'cli',
          );
          return;
        }
      }
      if (cmd === 'hatch') {
        if (parts[1]?.toLowerCase() === 'rect' && parts.length >= 4) {
          const p1 = this.parsePt(parts[2]);
          const p2 = this.parsePt(parts[3]);
          const pattern = (parts[4]?.toLowerCase() as HatchPattern | undefined) ?? 'diagonal';
          const spacing = parts[5] !== undefined && Number.isFinite(Number(parts[5])) ? Number(parts[5]) : 6;
          if (p1 && p2 && spacing > 0) {
            const boundary = [
              { x: p1.x, y: p1.y },
              { x: p2.x, y: p1.y },
              { x: p2.x, y: p2.y },
              { x: p1.x, y: p2.y },
            ];
            await this.commitEntity(
              { type: 'hatch2_d', boundary, pattern, spacing_mm: spacing, angle_rad: 0 },
              `Hatch (${pattern})`,
              'cli',
            );
            return;
          }
        }
      }
      if (cmd === 'block') {
        const sub = parts[1]?.toLowerCase();
        if (sub === 'def' && parts[2]) {
          await this.createBlockFromSelection(parts[2]);
          return;
        }
        if (sub === 'ins' && parts[2] && parts[3]) {
          const blkId = this.resolveBlockIdByName(parts[2]);
          const pos = this.parsePt(parts[3]);
          const sc = parts[4] !== undefined && Number.isFinite(Number(parts[4])) ? Number(parts[4]) : 1;
          const rot = parts[5] !== undefined && Number.isFinite(Number(parts[5])) ? (Number(parts[5]) * Math.PI) / 180 : 0;
          if (blkId && pos && sc > 0) {
            await this.insertBlock(blkId, pos, sc, rot);
            return;
          }
        }
      }
      if (cmd === 'layout' && parts[1]) {
        const m = parts[1].toLowerCase();
        if (m === 'model' || m === 'paper' || m === 'kertas') {
          await this.setLayoutMode(m === 'model' ? 'model' : 'paper');
          return;
        }
      }
      if (cmd === 'scale' && parts.length === 2 && parts[1].includes(':')) {
        const denom = Number(parts[1].split(':')[1]);
        if (Number.isFinite(denom) && denom > 0) {
          await this.setPaperScale(denom);
          return;
        }
      }
      if (cmd === 'title' && parts.length >= 4) {
        const cur = this.state?.document.metadata.paper_layout ?? {
          scale_denom: 1,
          viewport_center_mm: { x: 0, y: 0 },
          show_border: true,
          show_title_block: true,
          drawn_by: 'Draften User',
          drawing_no: 'DRF-001',
          revision: 'R0',
        };
        const next = await draftenApi.setPaperLayout(
          { ...cur, drawn_by: parts[1], drawing_no: parts[2], revision: parts[3] },
          'cli',
        );
        this.applyServerState(next);
        this.logMessage(`Title block → ${parts[2]} Rev ${parts[3]}`);
        return;
      }
      if (cmd === 'box' && parts.length >= 5) {
        const c = parts[1].split(',').map(Number);
        const w = Number(parts[2]);
        const d = Number(parts[3]);
        const h = Number(parts[4]);
        if (c.length === 3 && c.every(Number.isFinite) && w > 0 && d > 0 && h > 0) {
          const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
          const next = await draftenApi.addSolidPrimitive(
            `Box ${count + 1}`,
            { shape: 'box', width_mm: w, depth_mm: d, height_mm: h },
            { x: c[0], y: c[1], z: c[2] },
            [88, 138, 206, 255],
            'cli',
          );
          this.dockTab = 'features';
          this.applyServerState(next);
          await this.setViewportMode('3d');
          this.logMessage(`+ 3D Box ${w}×${d}×${h} mm via CLI`);
          return;
        }
      }
      if (cmd === 'cyl' && parts.length >= 4) {
        const c = parts[1].split(',').map(Number);
        const r = Number(parts[2]);
        const h = Number(parts[3]);
        if (c.length === 3 && c.every(Number.isFinite) && r > 0 && h > 0) {
          const count = Object.keys(this.state?.document.feature_dag?.nodes ?? {}).length;
          const next = await draftenApi.addSolidPrimitive(
            `Cylinder ${count + 1}`,
            { shape: 'cylinder', radius_mm: r, height_mm: h, segments: 32 },
            { x: c[0], y: c[1], z: c[2] },
            [66, 165, 138, 255],
            'cli',
          );
          this.dockTab = 'features';
          this.applyServerState(next);
          await this.setViewportMode('3d');
          this.logMessage(`+ 3D Cylinder R=${r} H=${h} mm via CLI`);
          return;
        }
      }
      if (cmd === 'extrude' || cmd === 'pad' || cmd === 'ekstrusi') {
        const depth = parts[1] !== undefined && Number.isFinite(Number(parts[1])) ? Number(parts[1]) : 18;
        await this.addExtrudeFromLatestSketch('pad', depth, 'cli');
        return;
      }
      if (cmd === 'cut' || cmd === 'potong') {
        const depth = parts[1] !== undefined && Number.isFinite(Number(parts[1])) ? Number(parts[1]) : 20;
        await this.addExtrudeFromLatestSketch('cut', depth, 'cli');
        return;
      }
      if (cmd === 'revolve') {
        const deg = parts[1] !== undefined && Number.isFinite(Number(parts[1])) ? Number(parts[1]) : 360;
        await this.addRevolveFromLatestSketch(deg, 'cli');
        return;
      }
      if (cmd === 'union' || cmd === 'gabung') {
        await this.addBooleanOnLatestSolids('union', 'cli');
        return;
      }
      if (cmd === 'subtract' || cmd === 'kurang') {
        await this.addBooleanOnLatestSolids('subtract', 'cli');
        return;
      }
      if (cmd === 'intersect' || cmd === 'irisan') {
        await this.addBooleanOnLatestSolids('intersect', 'cli');
        return;
      }
      if (cmd === 'fillet3d') {
        const r = parts[1] !== undefined && Number.isFinite(Number(parts[1])) ? Number(parts[1]) : 3;
        await this.addEdgeModifyOnLatestSolid('fillet', r, 'cli');
        return;
      }
      if (cmd === 'chamfer3d') {
        const d = parts[1] !== undefined && Number.isFinite(Number(parts[1])) ? Number(parts[1]) : 3;
        await this.addEdgeModifyOnLatestSolid('chamfer', d, 'cli');
        return;
      }
      if (cmd === 'osnap') {
        this.toggleOsnap();
        return;
      }
      if (cmd === 'ortho') {
        this.toggleOrtho();
        return;
      }
      if (cmd === 'polar') {
        this.togglePolar();
        return;
      }
      if (cmd === 'undo' || cmd === 'u') return this.doUndo();
      if (cmd === 'redo') return this.doRedo();
      if (cmd === 'unit' && parts[1] && ['mm', 'cm', 'm', 'in', 'ft'].includes(parts[1])) {
        return this.setDisplayUnit(parts[1] as DisplayUnit);
      }
      if (cmd === 'view' && parts[1] && ['iso', 'top', 'front', 'right'].includes(parts[1])) {
        this.setView(parts[1] as ViewPreset);
        return;
      }
      if (cmd === 'mode' && parts[1]) {
        const v = parts[1].toLowerCase();
        if (v === 'simple' || v === 'sederhana' || v === '2d') {
          this.setMode('simple');
          return;
        }
        if (v === 'full' || v === 'lengkap' || v === '3d') {
          this.setMode('full');
          return;
        }
      }
      if (cmd === 'theme' && parts[1]) {
        const v = parts[1].toLowerCase();
        if (v === 'dark' || v === 'gelap') {
          this.applyPresetTheme('dark');
          return;
        }
        if (v === 'light' || v === 'terang') {
          this.applyPresetTheme('light');
          return;
        }
      }
      if (cmd === 'paper' && parts[1]) {
        const p = parts[1].toUpperCase();
        if (['A4', 'A3', 'A2', 'A1', 'A0'].includes(p)) {
          return this.setPaper(p as PaperSize);
        }
      }
      if (cmd === 'export' && parts[1]) {
        const fmt = parts[1].toLowerCase();
        if (fmt === 'dxf' || fmt === 'svg' || fmt === 'pdf' || fmt === 'dwg') {
          await this.exportIo(fmt, parts[2]);
          return;
        }
      }
      if (cmd === 'import' && parts[1]) {
        await this.importIo(parts[1]);
        return;
      }
      if (cmd === 'dwg') {
        await this.checkDwgBridge();
        return;
      }
      if (cmd === 'save') return this.saveFile(parts[1]);
      if (cmd === 'load' && parts[1]) return this.loadFile(parts[1]);
      if (cmd === 'help' || cmd === 'bantuan') {
        this.logMessage(
          'line | polyline | circle | arc | ellipse | polygon | spline | move | copy | rotate | scale | mirror | offset | trim | extend | fillet | chamfer | layer | block | dim | dimr | dimd | dima | text | leader | hatch | layout | paper | export dxf|svg|pdf|dwg | import <path> | dwg | save | load',
        );
        return;
      }
      this.logMessage(`${this.t().msgUnknownCmd} (${raw})`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private resolveLayerIdByName(name: string): string | null {
    const layers = Object.values(this.state?.document.layers ?? {});
    const found = layers.find((l) => l.name.toLowerCase() === name.toLowerCase());
    return found?.id ?? null;
  }

  private resolveBlockIdByName(name: string): string | null {
    const blocks = Object.values(this.state?.document.blocks ?? {});
    const found = blocks.find((b) => b.name.toLowerCase() === name.toLowerCase());
    return found?.id ?? null;
  }

  private async createLayer(name: string, hex: string, lw: number, linetype: LineType) {
    try {
      const next = await draftenApi.createLayer(name, this.hexToRgb(hex), lw, linetype, 'ui');
      this.applyServerState(next);
      this.logMessage(`+ Layer "${name}" (${linetype})`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async updateLayer(
    id: string,
    patch: {
      name?: string;
      color?: { r: number; g: number; b: number; a: number };
      visible?: boolean;
      locked?: boolean;
      lineweight_mm?: number;
      linetype?: LineType;
    },
  ) {
    try {
      const next = await draftenApi.updateLayer(id, patch, 'ui');
      this.applyServerState(next);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async deleteLayer(id: string) {
    try {
      const next = await draftenApi.deleteLayer(id, 'ui');
      this.applyServerState(next);
      this.logMessage('- Layer deleted');
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async setActiveLayer(id: string) {
    try {
      const next = await draftenApi.setActiveLayer(id, 'ui');
      this.applyServerState(next);
      const name = next.document.layers[id]?.name ?? id.slice(0, 6);
      this.logMessage(`Active layer → ${name}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async createBlockFromSelection(name: string) {
    try {
      const entities = this.state?.document.entities ?? {};
      let sourceKinds: Record<string, unknown>[] = [];
      if (this.selectedEntityId && entities[this.selectedEntityId]) {
        sourceKinds = [entities[this.selectedEntityId].kind as unknown as Record<string, unknown>];
      } else {
        sourceKinds = Object.values(entities)
          .filter((e) => e.kind.type !== 'block_ref')
          .slice(0, 12)
          .map((e) => e.kind as unknown as Record<string, unknown>);
      }
      if (sourceKinds.length === 0) {
        // Provide a real parametric hex-hole bolt-head block when canvas is empty
        sourceKinds = [
          { type: 'polygon2_d', center: { x: 0, y: 0 }, radius_mm: 9, sides: 6, rotation_rad: 0 },
          { type: 'circle2_d', center: { x: 0, y: 0 }, radius_mm: 4.5 },
        ];
      }
      const next = await draftenApi.defineBlock(
        {
          id: crypto.randomUUID(),
          name,
          base_point: { x: 0, y: 0 },
          entities: sourceKinds,
        },
        'ui',
      );
      this.applyServerState(next);
      this.logMessage(`+ Block "${name}" (${sourceKinds.length} entities)`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async insertBlock(blockId: string, pos: { x: number; y: number }, scale: number, rot: number) {
    try {
      const next = await draftenApi.insertBlockRef(blockId, pos, scale, rot, 'ui');
      this.applyServerState(next);
      this.logMessage(`+ BlockRef @ (${pos.x}, ${pos.y}) ×${scale}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async deleteBlock(id: string) {
    try {
      const next = await draftenApi.deleteBlock(id, 'ui');
      this.applyServerState(next);
      this.logMessage('- Block deleted');
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async setLayoutMode(mode: LayoutMode) {
    try {
      const next = await draftenApi.setLayoutMode(mode, 'ui');
      this.applyServerState(next);
      this.logMessage(`Layout → ${mode.toUpperCase()}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async setPaperScale(denom: number) {
    try {
      const cur = this.state?.document.metadata.paper_layout ?? {
        scale_denom: 1,
        viewport_center_mm: { x: 0, y: 0 },
        show_border: true,
        show_title_block: true,
        drawn_by: 'Draften User',
        drawing_no: 'DRF-001',
        revision: 'R0',
      };
      const next = await draftenApi.setPaperLayout({ ...cur, scale_denom: denom }, 'ui');
      this.applyServerState(next);
      this.logMessage(`Plot scale → 1:${denom}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async exportIo(format: 'dxf' | 'svg' | 'pdf' | 'dwg', customPath?: string) {
    try {
      if (customPath) {
        const res = await draftenApi.exportFile(format, customPath);
        this.logMessage(
          `${format.toUpperCase()} exported (${res.bytes_written} B) → ${res.exported_path}`,
        );
        return;
      }
      if (isTauriRuntime()) {
        const baseName = (this.state?.document.metadata.title ?? 'draften_export').replace(
          /[^\w.-]+/g,
          '_',
        );
        const picked = await saveNativeFileDialog(`${baseName}.${format}`, [
          { name: `${format.toUpperCase()} File`, extensions: [format] },
        ]);
        if (!picked) return;
        const target = picked.toLowerCase().endsWith(`.${format}`) ? picked : `${picked}.${format}`;
        const res = await draftenApi.exportFile(format, target);
        this.logMessage(
          `${format.toUpperCase()} exported (${res.bytes_written} B) → ${res.exported_path}`,
        );
        return;
      }
      if (format === 'dwg') {
        this.logMessage(
          this.locale === 'id'
            ? 'Ekspor DWG memerlukan aplikasi desktop Draften + LibreDWG eksternal.'
            : 'DWG export requires the Draften desktop app + external LibreDWG.',
        );
        return;
      }
      const res = await draftenApi.exportBytes(format);
      const mime =
        format === 'svg' ? 'image/svg+xml' : format === 'pdf' ? 'application/pdf' : 'application/dxf';
      const filename = `draften_export.${format}`;
      this.downloadBase64(res.bytes_base64, filename, mime);
      this.logMessage(`${format.toUpperCase()} exported (${res.bytes_written} B) → ${filename}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async importIoWithDialog(format: 'dxf' | 'svg' | 'dwg') {
    try {
      if (isTauriRuntime()) {
        const picked = await openNativeFileDialog([
          { name: `${format.toUpperCase()} File`, extensions: [format] },
        ]);
        if (!picked) return;
        await this.importIo(picked);
        return;
      }
      if (format === 'dwg') {
        await this.checkDwgBridge();
        return;
      }
      const file = await this.pickBrowserFile(`.${format}`);
      if (!file) return;
      const b64 = await this.fileToBase64(file);
      const res = await draftenApi.importBytes(file.name, b64);
      this.applyServerState(res.state);
      this.logMessage(
        `Imported ${res.format.toUpperCase()} (${res.state.entity_count} entities) from ${file.name}`,
      );
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async importIo(path: string) {
    try {
      const res = await draftenApi.importFile(path);
      this.applyServerState(res.state);
      this.logMessage(
        `Imported ${res.format.toUpperCase()} (${res.state.entity_count} entities) from ${path}`,
      );
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private bindFileDrop(): void {
    // 1. Native Tauri drag-and-drop (full OS path emitted from Rust window event)
    void listenNativeFileDrop((droppedPath) => {
      const lower = droppedPath.toLowerCase();
      if (lower.endsWith('.drf')) {
        void this.loadFile(droppedPath);
      } else if (lower.endsWith('.dxf') || lower.endsWith('.svg')) {
        void this.importIo(droppedPath);
      }
    });

    // 2. HTML5 drag-and-drop fallback onto the canvas (browser/dev/Playwright)
    const dropZone = this.root.querySelector<HTMLElement>('#cad-canvas');
    if (!dropZone) return;
    dropZone.addEventListener('dragover', (e) => {
      e.preventDefault();
    });
    dropZone.addEventListener('drop', (e) => {
      e.preventDefault();
      const file = e.dataTransfer?.files?.[0];
      if (!file) return;
      const lower = file.name.toLowerCase();
      if (!lower.endsWith('.drf') && !lower.endsWith('.dxf') && !lower.endsWith('.svg')) {
        this.logMessage(
          this.locale === 'id'
            ? `Format tidak didukung untuk seret-lepas: ${file.name}`
            : `Unsupported drop format: ${file.name}`,
        );
        return;
      }
      void (async () => {
        try {
          const b64 = await this.fileToBase64(file);
          if (lower.endsWith('.drf')) {
            const res = await draftenApi.loadDrfBytes(file.name, b64);
            this.applyServerState(res.state);
            this.logMessage(`${this.t().msgLoaded} ${res.state.document.metadata.title}`);
          } else {
            const res = await draftenApi.importBytes(file.name, b64);
            this.applyServerState(res.state);
            this.logMessage(
              `Imported ${res.format.toUpperCase()} (${res.state.entity_count} entities) from ${file.name}`,
            );
          }
        } catch (err) {
          this.logMessage(`Error: ${String(err)}`);
        }
      })();
    });
  }

  private async checkDwgBridge() {
    try {
      const st = await draftenApi.dwgStatus();
      this.logMessage(this.locale === 'id' ? st.message_id : st.message_en);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private bindGlobalKeys(): void {
    window.addEventListener('keydown', (e) => {
      const target = e.target as HTMLElement;
      const typing =
        target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.tagName === 'SELECT';

      if (e.key === 'F3') {
        e.preventDefault();
        this.toggleOsnap();
        return;
      }
      if (e.key === 'F8') {
        e.preventDefault();
        this.toggleOrtho();
        return;
      }
      if (e.key === 'F10') {
        e.preventDefault();
        this.togglePolar();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        this.root.querySelector<HTMLInputElement>('#cmd-search')?.focus();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !e.shiftKey) {
        e.preventDefault();
        void this.doUndo();
        return;
      }
      if (
        (e.ctrlKey || e.metaKey) &&
        (e.key.toLowerCase() === 'y' || (e.shiftKey && e.key.toLowerCase() === 'z'))
      ) {
        e.preventDefault();
        void this.doRedo();
        return;
      }
      if (typing) return;

      const key = e.key.toLowerCase();
      if (key === 'enter' && (this.activeTool === 'polyline' || this.activeTool === 'spline')) {
        this.viewport?.finishMultiPoint();
        return;
      }
      if (key === this.shortcuts.line) this.setTool('line');
      else if (key === this.shortcuts.circle) this.setTool('circle');
      else if (key === this.shortcuts.select) this.setTool('select');
      else if (key === this.shortcuts.delete) this.setTool('delete');
      else if (key === 'escape') this.setTool('select');
    });
  }

  private esc(s: string): string {
    return s
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;');
  }
}

const mount = document.getElementById('app');
if (mount) {
  new DraftenApp(mount);
}
