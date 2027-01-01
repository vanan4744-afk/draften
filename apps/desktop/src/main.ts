import './styles.css';
import { draftenApi } from './api';
import { I18N } from './i18n';
import { renderIcon } from './icons';
import { applyThemeToDocument, DARK_THEME, LIGHT_THEME } from './themes';
import type {
  DisplayUnit,
  Locale,
  PaperSize,
  ProjectionAngle,
  RibbonTabId,
  ServerState,
  ThemeName,
  ThemeTokens,
  ToolId,
  UiMode,
  ViewPreset,
} from './types';
import { formatMm } from './types';
import { DraftingViewport } from './viewport';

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
const DEFAULT_SAVE_PATH = '/home/antigravity/vanan4744-afk/-DraftCore/target/draften_session.dcore';
const FIXTURE_V0_PATH = '/home/antigravity/vanan4744-afk/-DraftCore/tests/fixtures/sample_v0.dcore';
const FIXTURE_V1_PATH = '/home/antigravity/vanan4744-afk/-DraftCore/tests/fixtures/sample_v1.dcore';

class DraftenApp {
  private readonly root: HTMLElement;
  private viewport: DraftingViewport | null = null;
  private state: ServerState | null = null;
  private online = false;

  private locale: Locale = (localStorage.getItem(STORAGE_LOCALE_KEY) as Locale) || 'id';
  private uiMode: UiMode = 'full';
  private activeTab: RibbonTabId = 'home';
  private activeTool: ToolId = 'select';
  private selectedEntityId: string | null = null;
  private showGrid = true;
  private snapEnabled = true;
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
    void this.bootstrapBackend();
  }

  private t() {
    return I18N[this.locale];
  }

  private loadPreferences(): void {
    try {
      const savedTheme = localStorage.getItem(STORAGE_THEME_KEY);
      if (savedTheme) {
        const parsed = JSON.parse(savedTheme) as { name: ThemeName; tokens: ThemeTokens };
        if (parsed?.tokens?.canvas) {
          this.themeName = parsed.name;
          this.themeTokens = parsed.tokens;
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

  private async bootstrapBackend(): Promise<void> {
    this.online = await draftenApi.health();
    if (this.online) {
      try {
        this.state = await draftenApi.getState();
        this.viewport?.setScene(this.state.render_scene);
        this.viewport?.setDisplayUnit(this.state.document.metadata.display_unit);
        this.viewport?.setPreviewActive(this.state.preview_active);
        this.logMessage(
          this.locale === 'id'
            ? 'Terhubung ke inti Rust Command Bus (f64, satuan internal mm).'
            : 'Connected to Rust Command Bus core (f64, internal unit mm).',
        );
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
    this.viewport?.setScene(next.render_scene);
    this.viewport?.setDisplayUnit(next.document.metadata.display_unit);
    this.viewport?.setPreviewActive(next.preview_active);
    this.refreshDynamicUi();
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
        onClickEntity: (id) => {
          if (this.activeTool === 'delete' && id) {
            void this.deleteEntity(id);
          } else {
            this.selectedEntityId = id;
            this.refreshDocks();
          }
        },
        onCursorMove: (wx, wy, wz) => {
          this.cursorWorld = { x: wx, y: wy, z: wz };
          this.refreshStatusBar();
        },
        onViewChange: (preset) => {
          this.logMessage(`View → ${preset.toUpperCase()}`);
          this.refreshStatusBar();
        },
      });
    }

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
      { label: t.tools.circle, kw: 'circle lingkaran c draw', key: this.shortcuts.circle.toUpperCase(), run: () => this.setTool('circle') },
      { label: t.tools.select, kw: 'select pan pilih geser v', key: this.shortcuts.select.toUpperCase(), run: () => this.setTool('select') },
      { label: t.tools.delete, kw: 'delete hapus erase d', key: this.shortcuts.delete.toUpperCase(), run: () => this.setTool('delete') },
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
      { label: t.tools.save, kw: 'save simpan dcore', key: '', run: () => void this.saveFile() },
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

    const precisionPanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn ${this.showGrid ? 'active' : ''}" data-act="toggle-grid" type="button">
            ${renderIcon('grid', 'precision')}
            <span>${t.tools.grid}</span>
          </button>
          <button class="tool-btn ${this.snapEnabled ? 'active' : ''}" data-act="toggle-snap" type="button">
            ${renderIcon('snap', 'precision')}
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
          <button class="tool-btn" data-act="load-v0" type="button">
            ${renderIcon('migrate', 'modify')}
            <span>${t.tools.loadV0}</span>
          </button>
          <button class="tool-btn" data-act="load-v1" type="button">
            ${renderIcon('open', 'mono')}
            <span>${t.tools.loadV1}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.document}</div>
      </div>
    `;

    const futurePanel = `
      <div class="ribbon-panel">
        <div class="panel-tools">
          <button class="tool-btn" disabled title="${t.futureTooltip}" type="button">
            ${renderIcon('extrude', 'mono')}
            <span>${t.tools.extrude}</span>
            <span class="future-tag">${t.futureBadge}</span>
          </button>
          <button class="tool-btn" disabled title="${t.futureTooltip}" type="button">
            ${renderIcon('sketch3d', 'mono')}
            <span>${t.tools.sketch3d}</span>
            <span class="future-tag">${t.futureBadge}</span>
          </button>
        </div>
        <div class="panel-label">${t.panels.future3d}</div>
      </div>
    `;

    switch (tab) {
      case 'home':
        return createPanel + modifyPanel + precisionPanel + viewPanel + previewPanel;
      case 'draw':
        return createPanel + precisionPanel;
      case 'edit':
        return modifyPanel + previewPanel;
      case 'model':
        return futurePanel + viewPanel;
      case 'annotate':
        return `
          <div class="ribbon-panel">
            <div class="panel-tools">
              <button class="tool-btn" data-act="unit-mm" type="button">${renderIcon('ruler', 'annotate')}<span>mm</span></button>
              <button class="tool-btn" data-act="unit-cm" type="button">${renderIcon('ruler', 'mono')}<span>cm</span></button>
              <button class="tool-btn" data-act="unit-m" type="button">${renderIcon('ruler', 'mono')}<span>m</span></button>
              <button class="tool-btn" data-act="unit-in" type="button">${renderIcon('ruler', 'mono')}<span>in</span></button>
              <button class="tool-btn" data-act="unit-ft" type="button">${renderIcon('ruler', 'mono')}<span>ft</span></button>
            </div>
            <div class="panel-label">${t.panels.unitsPaper}</div>
          </div>
        `;
      case 'view':
        return viewPanel + precisionPanel + previewPanel;
      case 'file':
        return docPanel + previewPanel;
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
            this.setTool('line');
            break;
          case 'tool-circle':
            this.setTool('circle');
            break;
          case 'tool-select':
            this.setTool('select');
            break;
          case 'tool-delete':
            this.setTool('delete');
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
          case 'toggle-snap':
            this.snapEnabled = !this.snapEnabled;
            this.viewport?.setSnapEnabled(this.snapEnabled);
            this.refreshRibbon();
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
          case 'load-v0':
            void this.loadFile(FIXTURE_V0_PATH);
            break;
          case 'load-v1':
            void this.loadFile(FIXTURE_V1_PATH);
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

  private refreshDocks(): void {
    const t = this.t();
    const left = this.root.querySelector('#dock-left');
    const right = this.root.querySelector('#dock-right');
    if (!left || !right) return;

    const unit = this.state?.document.metadata.display_unit ?? 'mm';
    const entities = Object.values(this.state?.document.entities ?? {});

    left.innerHTML = `
      <div class="dock-header">${t.dockLeftTitle} (${entities.length})</div>
      <div class="dock-scroll">
        ${
          entities.length === 0
            ? `<p style="margin:0;font-size:11px;color:var(--dc-text-muted)">${t.noEntities}</p>`
            : entities
                .map((ent) => {
                  const sel = ent.id === this.selectedEntityId ? 'selected' : '';
                  if (ent.kind.type === 'line2_d') {
                    const len = Math.hypot(
                      ent.kind.end.x - ent.kind.start.x,
                      ent.kind.end.y - ent.kind.start.y,
                    );
                    return `
                      <div class="entity-item ${sel}" data-ent="${ent.id}">
                        <div class="entity-meta">
                          <strong>${t.tools.line}</strong>
                          <span>L = ${formatMm(len, unit, 1)}</span>
                        </div>
                        <button class="mini-del-btn" data-del="${ent.id}" type="button" title="${t.tools.delete}">
                          ${renderIcon('delete', 'danger', 14)}
                        </button>
                      </div>
                    `;
                  }
                  return `
                    <div class="entity-item ${sel}" data-ent="${ent.id}">
                      <div class="entity-meta">
                        <strong>${t.tools.circle}</strong>
                        <span>R = ${formatMm(ent.kind.radius_mm, unit, 1)}</span>
                      </div>
                      <button class="mini-del-btn" data-del="${ent.id}" type="button" title="${t.tools.delete}">
                        ${renderIcon('delete', 'danger', 14)}
                      </button>
                    </div>
                  `;
                })
                .join('')
        }
      </div>
    `;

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
      const toolHint =
        this.activeTool === 'line'
          ? t.msgLineHint
          : this.activeTool === 'circle'
            ? t.msgCircleHint
            : this.activeTool === 'delete'
              ? t.msgDeleteHint
              : '';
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
    bar.innerHTML = `
      <span>X: ${formatMm(this.cursorWorld.x, unit, 1)}  |  Y: ${formatMm(this.cursorWorld.y, unit, 1)}  |  Z: ${formatMm(this.cursorWorld.z, unit, 1)}</span>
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
      { key: 'gridMajor', label: t.colorGrid },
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
          this.themeTokens = {
            ribbon: parsed.ribbon,
            canvas: parsed.canvas,
            gridMajor: parsed.gridMajor,
            gridMinor: parsed.gridMinor,
            panel: parsed.panel,
            text: parsed.text,
            highlight: parsed.highlight,
          };
          applyThemeToDocument(this.themeName, this.themeTokens);
          this.viewport?.setTheme(this.themeTokens);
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
    this.viewport?.setTool(tool);
    this.refreshRibbon();
    this.refreshPreviewAndHint();
    const t = this.t();
    this.logMessage(
      tool === 'line'
        ? t.msgLineHint
        : tool === 'circle'
          ? t.msgCircleHint
          : tool === 'delete'
            ? t.msgDeleteHint
            : t.msgSelectHint,
    );
  }

  private setView(preset: ViewPreset): void {
    this.viewport?.setViewPreset(preset);
    this.refreshRibbon();
    this.refreshStatusBar();
  }

  private applyPresetTheme(name: 'light' | 'dark'): void {
    this.themeName = name;
    this.themeTokens = { ...(name === 'dark' ? DARK_THEME : LIGHT_THEME) };
    applyThemeToDocument(name, this.themeTokens);
    this.viewport?.setTheme(this.themeTokens);
    this.saveThemePreference();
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
      const next = await draftenApi.beginPreview('Stage 1B Preview', 'ui');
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
      this.applyServerState(next);
      this.logMessage('New .dcore document initialized.');
    } catch (err) {
      this.logMessage(String(err));
    }
  }

  private async saveFile(customPath?: string) {
    try {
      const res = await draftenApi.saveDcore(customPath ?? DEFAULT_SAVE_PATH);
      this.applyServerState(res.state);
      this.logMessage(`${this.t().msgSaved} ${res.saved_path}`);
    } catch (err) {
      this.logMessage(`Error: ${String(err)}`);
    }
  }

  private async loadFile(path: string) {
    try {
      const res = await draftenApi.loadDcore(path);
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

  private async runCliCommand(raw: string): Promise<void> {
    const parts = raw.trim().split(/\s+/);
    const cmd = parts[0]?.toLowerCase() ?? '';

    if ((cmd === 'line' || cmd === 'garis') && parts.length >= 3) {
      const p1 = parts[1].split(',').map(Number);
      const p2 = parts[2].split(',').map(Number);
      if (p1.length === 2 && p2.length === 2 && [...p1, ...p2].every(Number.isFinite)) {
        await this.commitLine(p1[0], p1[1], p2[0], p2[1], 'cli');
        return;
      }
    }
    if ((cmd === 'circle' || cmd === 'lingkaran') && parts.length >= 3) {
      const c = parts[1].split(',').map(Number);
      const r = Number(parts[2]);
      if (c.length === 2 && c.every(Number.isFinite) && Number.isFinite(r) && r > 0) {
        await this.commitCircle(c[0], c[1], r, 'cli');
        return;
      }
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
    if (cmd === 'save') return this.saveFile(parts[1]);
    if (cmd === 'load' && parts[1]) return this.loadFile(parts[1]);
    if (cmd === 'help' || cmd === 'bantuan') {
      this.logMessage('line x1,y1 x2,y2 | circle cx,cy r | undo | redo | unit mm|cm|m|in|ft | view iso|top|front|right | mode simple|full | theme light|dark | save | load <path>');
      return;
    }
    this.logMessage(`${this.t().msgUnknownCmd} (${raw})`);
  }

  private bindGlobalKeys(): void {
    window.addEventListener('keydown', (e) => {
      const target = e.target as HTMLElement;
      const typing =
        target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.tagName === 'SELECT';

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
