import type {
  DisplayUnit,
  LayoutMode,
  LineType,
  PaperLayout,
  PaperSize,
  ProjectionAngle,
  RenderScene,
  SnapCandidate,
  ThemeTokens,
  ToolId,
  ViewPreset,
} from './types';
import { formatMm } from './types';

export interface ViewportCallbacks {
  onCommitLine: (x1: number, y1: number, x2: number, y2: number) => void;
  onCommitCircle: (cx: number, cy: number, radiusMm: number) => void;
  onCommitEntity: (kind: Record<string, unknown>, label: string) => void;
  onModifyClick: (entityId: string | null, worldPoint: { x: number; y: number }) => void;
  onClickEntity: (entityId: string | null) => void;
  onCursorMove: (wx: number, wy: number, wz: number, snapLabel?: string) => void;
  onViewChange: (preset: ViewPreset) => void;
}

interface Vec3 {
  x: number;
  y: number;
  z: number;
}

interface Basis {
  right: Vec3;
  up: Vec3;
  forward: Vec3;
}

/** Z-up camera bases matching Rust `dc_render::ViewPreset::basis`. */
function getBasis(preset: ViewPreset): Basis {
  const s2 = Math.SQRT1_2;
  const s3 = 1 / Math.sqrt(3);
  const s6 = 1 / Math.sqrt(6);
  switch (preset) {
    case 'top':
      return {
        right: { x: 1, y: 0, z: 0 },
        up: { x: 0, y: 1, z: 0 },
        forward: { x: 0, y: 0, z: 1 },
      };
    case 'front':
      return {
        right: { x: 1, y: 0, z: 0 },
        up: { x: 0, y: 0, z: 1 },
        forward: { x: 0, y: -1, z: 0 },
      };
    case 'right':
      return {
        right: { x: 0, y: 1, z: 0 },
        up: { x: 0, y: 0, z: 1 },
        forward: { x: 1, y: 0, z: 0 },
      };
    case 'iso':
    default:
      return {
        right: { x: s2, y: s2, z: 0 },
        up: { x: -s6, y: s6, z: 2 * s6 },
        forward: { x: s3, y: -s3, z: s3 },
      };
  }
}

function dot(a: Vec3, b: Vec3): number {
  return a.x * b.x + a.y * b.y + a.z * b.z;
}

interface FaceHitRegion {
  preset: ViewPreset;
  points: Array<[number, number]>;
}

const DRAW_TOOLS = new Set<ToolId>(['line', 'polyline', 'circle', 'arc', 'ellipse', 'polygon', 'spline']);
const MODIFY_TOOLS = new Set<ToolId>([
  'move',
  'copy',
  'rotate',
  'scale',
  'mirror',
  'offset',
  'trim',
  'extend',
  'fillet',
  'chamfer',
]);

/**
 * Interactive high-DPI Drafting Viewport rendering exact origin-relative `f32`
 * vertex segments emitted by Rust `dc-render`, complete with isometric/ortho grid,
 * OSNAP markers, Ortho/Polar guides, clickable ViewCube (`TOP`/`FRONT`/`RIGHT`),
 * live Z-up coordinate triad, layer colors/linetypes, annotations, and ISO/SNI Paper Layout.
 */
export class DraftingViewport {
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly callbacks: ViewportCallbacks;

  private scene: RenderScene | null = null;
  private tokens: ThemeTokens;
  private displayUnit: DisplayUnit = 'mm';
  private viewPreset: ViewPreset = 'iso';
  private showGrid = true;
  private snapEnabled = true;
  private osnapEnabled = true;
  private orthoEnabled = false;
  private polarEnabled = true;
  private readonly snapStepMm = 10;
  private tool: ToolId = 'select';
  private selectedEntityId: string | null = null;
  private secondaryEntityId: string | null = null;
  private previewActive = false;
  private layoutMode: LayoutMode = 'model';
  private paperDimsMm: [number, number] = [420, 297];
  private paperSize: PaperSize = 'A3';
  private paperTitle = 'Draften';
  private projectionAngle: ProjectionAngle = 'first_angle_iso_sni';
  private paperLayout: PaperLayout = {
    scale_denom: 1,
    viewport_center_mm: { x: 0, y: 0 },
    show_border: true,
    show_title_block: true,
    drawn_by: 'Draften User',
    drawing_no: 'DRF-001',
    revision: 'R0',
  };

  // Camera state (in pixels per mm & screen pan offset)
  private zoom = 2.6;
  private panX = 0;
  private panY = 0;

  // Interaction state
  private width = 800;
  private height = 500;
  private dpr = 1;
  private pointerDown = false;
  private lastPointerX = 0;
  private lastPointerY = 0;
  private isPanning = false;
  private anchorWorld: { x: number; y: number } | null = null;
  private multiPoints: Array<{ x: number; y: number }> = [];
  private arcRadiusPt: { x: number; y: number } | null = null;
  private hoverWorld: { x: number; y: number } = { x: 0, y: 0 };
  private activeSnap: SnapCandidate | null = null;
  private snapQueryBusy = false;
  private hoveredCubeFace: ViewPreset | null = null;
  private cubeRegions: FaceHitRegion[] = [];
  private activePointers = new Map<number, { x: number; y: number }>();
  private lastPinchDist = 0;
  private rafPending = false;
  private resizeObserver: ResizeObserver;

  constructor(
    canvas: HTMLCanvasElement,
    tokens: ThemeTokens,
    callbacks: ViewportCallbacks,
  ) {
    this.canvas = canvas;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2D canvas context unavailable');
    this.ctx = ctx;
    this.tokens = tokens;
    this.callbacks = callbacks;

    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(this.canvas);
    this.bindEvents();
    this.resize();
  }

  public destroy(): void {
    this.resizeObserver.disconnect();
  }

  public setScene(scene: RenderScene): void {
    this.scene = scene;
    this.scheduleRender();
  }

  public setTheme(tokens: ThemeTokens): void {
    this.tokens = tokens;
    this.scheduleRender();
  }

  public setDisplayUnit(unit: DisplayUnit): void {
    this.displayUnit = unit;
    this.scheduleRender();
  }

  public setTool(tool: ToolId): void {
    this.tool = tool;
    this.anchorWorld = null;
    this.arcRadiusPt = null;
    this.multiPoints = [];
    this.canvas.style.cursor = DRAW_TOOLS.has(tool)
      ? 'crosshair'
      : tool === 'delete'
        ? 'not-allowed'
        : MODIFY_TOOLS.has(tool)
          ? 'cell'
          : 'grab';
    this.scheduleRender();
  }

  public finishMultiPoint(): void {
    if (this.tool === 'polyline' && this.multiPoints.length >= 2) {
      const pts = this.multiPoints.slice();
      this.multiPoints = [];
      this.anchorWorld = null;
      this.callbacks.onCommitEntity(
        { type: 'polyline2_d', points: pts, closed: false },
        `Polyline (${pts.length} pts)`,
      );
      this.scheduleRender();
    } else if (this.tool === 'spline' && this.multiPoints.length >= 2) {
      const pts = this.multiPoints.slice();
      this.multiPoints = [];
      this.anchorWorld = null;
      this.callbacks.onCommitEntity(
        { type: 'spline2_d', control_points: pts, closed: false },
        `Spline (${pts.length} pts)`,
      );
      this.scheduleRender();
    }
  }

  public setOsnapEnabled(enabled: boolean): void {
    this.osnapEnabled = enabled;
    if (!enabled) this.activeSnap = null;
    this.scheduleRender();
  }

  public setOrthoEnabled(enabled: boolean): void {
    this.orthoEnabled = enabled;
    this.scheduleRender();
  }

  public setPolarEnabled(enabled: boolean): void {
    this.polarEnabled = enabled;
    this.scheduleRender();
  }

  public setSecondaryEntity(id: string | null): void {
    this.secondaryEntityId = id;
    this.scheduleRender();
  }

  public setLayoutMeta(meta: {
    mode: LayoutMode;
    paperDimsMm: [number, number];
    paperSize: PaperSize;
    title: string;
    projection: ProjectionAngle;
    layout: PaperLayout;
  }): void {
    this.layoutMode = meta.mode;
    this.paperDimsMm = meta.paperDimsMm;
    this.paperSize = meta.paperSize;
    this.paperTitle = meta.title;
    this.projectionAngle = meta.projection;
    this.paperLayout = meta.layout;
    this.scheduleRender();
  }

  public setViewPreset(preset: ViewPreset): void {
    this.viewPreset = preset;
    this.anchorWorld = null;
    this.scheduleRender();
  }

  public getViewPreset(): ViewPreset {
    return this.viewPreset;
  }

  public setShowGrid(show: boolean): void {
    this.showGrid = show;
    this.scheduleRender();
  }

  public setSnapEnabled(snap: boolean): void {
    this.snapEnabled = snap;
    this.scheduleRender();
  }

  public setSelectedEntity(id: string | null): void {
    this.selectedEntityId = id;
    this.scheduleRender();
  }

  public setPreviewActive(active: boolean): void {
    this.previewActive = active;
    this.scheduleRender();
  }

  public fitView(): void {
    this.panX = 0;
    this.panY = 20;
    this.zoom = 2.6;
    this.scheduleRender();
  }

  public resize(): void {
    const rect = this.canvas.getBoundingClientRect();
    this.width = Math.max(200, Math.floor(rect.width));
    this.height = Math.max(180, Math.floor(rect.height));
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = Math.floor(this.width * this.dpr);
    this.canvas.height = Math.floor(this.height * this.dpr);
    this.scheduleRender();
  }

  private scheduleRender(): void {
    if (this.rafPending) return;
    this.rafPending = true;
    requestAnimationFrame(() => {
      this.rafPending = false;
      this.render();
    });
  }

  private project(wx: number, wy: number, wz: number): [number, number] {
    const b = getBasis(this.viewPreset);
    const p: Vec3 = { x: wx, y: wy, z: wz };
    const sx = this.width * 0.5 + this.panX + dot(p, b.right) * this.zoom;
    const sy = this.height * 0.52 + this.panY - dot(p, b.up) * this.zoom;
    return [sx, sy];
  }

  /** Intersect screen ray with working plane (Z=0 for iso/top, Y=0 for front, X=0 for right). */
  private unprojectToPlane(sx: number, sy: number): { x: number; y: number } {
    const b = getBasis(this.viewPreset);
    const u = (sx - (this.width * 0.5 + this.panX)) / this.zoom;
    const v = -(sy - (this.height * 0.52 + this.panY)) / this.zoom;

    let x = 0;
    let y = 0;
    if (this.viewPreset === 'iso') {
      // Solve u = r.x*x + r.y*y, v = u.x*x + u.y*y for Z=0 plane
      const det = b.right.x * b.up.y - b.right.y * b.up.x;
      if (Math.abs(det) > 1e-9) {
        x = (u * b.up.y - b.right.y * v) / det;
        y = (b.right.x * v - u * b.up.x) / det;
      }
    } else {
      x = u;
      y = v;
    }

    if (this.snapEnabled) {
      x = Math.round(x / this.snapStepMm) * this.snapStepMm;
      y = Math.round(y / this.snapStepMm) * this.snapStepMm;
    }
    return { x, y };
  }

  private render(): void {
    const ctx = this.ctx;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);

    if (this.layoutMode === 'paper') {
      this.drawPaperLayout(ctx);
      return;
    }

    // 1. Clean drafting-paper background (token-driven)
    ctx.fillStyle = this.tokens.canvas;
    ctx.fillRect(0, 0, this.width, this.height);

    // 2. Crisp isometric or orthographic grid
    if (this.showGrid) {
      this.drawGrid(ctx);
    }

    // 3. Subtle origin axes on the drafting plane
    this.drawPlaneAxes(ctx);

    // 4. Rust-extracted origin-relative geometry (`RenderScene`)
    this.drawSceneGeometry(ctx, false);
    this.drawSceneTexts(ctx, false);

    // 5. Rubber-band live preview while drawing
    this.drawActivePreview(ctx);

    // 6. Top-right clickable ViewCube
    this.drawViewCube(ctx);

    // 7. Bottom-left Z-up Coordinate Triad
    this.drawTriad(ctx);
  }

  private drawPaperLayout(ctx: CanvasRenderingContext2D): void {
    const dark = this.isDark(this.tokens.panel);
    ctx.fillStyle = dark ? '#1E2024' : '#C8CCD2';
    ctx.fillRect(0, 0, this.width, this.height);

    const [sheetW, sheetH] = this.paperDimsMm;
    const padX = 28;
    const padTop = 38;
    const padBottom = 18;
    const fitScale = Math.min(
      (this.width - padX * 2) / sheetW,
      (this.height - padTop - padBottom) / sheetH,
    );
    const sw = sheetW * fitScale;
    const sh = sheetH * fitScale;
    const ox = (this.width - sw) * 0.5;
    const oy = padTop + (this.height - padTop - padBottom - sh) * 0.5;

    ctx.save();
    // Crisp paper drop shadow + pure white ISO 216 sheet
    ctx.fillStyle = 'rgba(0,0,0,0.22)';
    ctx.fillRect(ox + 5, oy + 6, sw, sh);
    ctx.fillStyle = '#FFFFFF';
    ctx.fillRect(ox, oy, sw, sh);
    ctx.strokeStyle = '#3A3A3C';
    ctx.lineWidth = 1;
    ctx.strokeRect(ox, oy, sw, sh);

    const mLeft = 20 * fitScale;
    const mOther = 10 * fitScale;
    const bx = ox + mLeft;
    const by = oy + mOther;
    const bw = sw - mLeft - mOther;
    const bh = sh - mOther * 2;

    if (this.paperLayout.show_border) {
      ctx.strokeStyle = '#1C1C1E';
      ctx.lineWidth = 1.6;
      ctx.strokeRect(bx, by, bw, bh);
    }

    // Clip model geometry cleanly inside the sheet border scaled at 1 : scale_denom
    ctx.save();
    ctx.beginPath();
    ctx.rect(bx + 1, by + 1, bw - 2, bh - 2);
    ctx.clip();

    const denom = Math.max(0.01, this.paperLayout.scale_denom || 1);
    const paperZoom = fitScale / denom;
    const vpCx = bx + bw * 0.46;
    const vpCy = by + bh * 0.48;
    const center = this.paperLayout.viewport_center_mm;

    if (this.scene) {
      const toPaper = (gx: number, gy: number): [number, number] => [
        vpCx + (gx - center.x) * paperZoom,
        vpCy - (gy - center.y) * paperZoom,
      ];
      for (const seg of this.scene.segments) {
        const [x1, y1] = toPaper(seg.start_gpu[0], seg.start_gpu[1]);
        const [x2, y2] = toPaper(seg.end_gpu[0], seg.end_gpu[1]);
        ctx.beginPath();
        ctx.setLineDash(this.dashPattern(seg.linetype));
        ctx.moveTo(x1, y1);
        ctx.lineTo(x2, y2);
        ctx.strokeStyle = this.resolveLayerColor(seg.color, false);
        ctx.lineWidth = Math.max(0.75, seg.lineweight_mm * fitScale * 1.6);
        ctx.lineCap = 'round';
        ctx.stroke();
      }
      ctx.setLineDash([]);
      for (const txt of this.scene.texts ?? []) {
        const [tx, ty] = toPaper(txt.position_gpu[0], txt.position_gpu[1]);
        ctx.save();
        ctx.translate(tx, ty);
        ctx.rotate(-txt.rotation_rad);
        ctx.fillStyle = this.resolveLayerColor(txt.color, false);
        ctx.font = `600 ${Math.max(8, txt.height_mm * paperZoom)}px system-ui, -apple-system, sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(txt.text, 0, 0);
        ctx.restore();
      }
    }
    ctx.restore();

    // ISO/SNI Title Block (Etiket Gambar) bottom-right
    if (this.paperLayout.show_title_block) {
      const tw = Math.min(bw * 0.56, 175 * fitScale);
      const th = Math.min(bh * 0.24, 42 * fitScale);
      const tx = bx + bw - tw;
      const ty = by + bh - th;
      ctx.fillStyle = '#FFFFFF';
      ctx.fillRect(tx, ty, tw, th);
      ctx.strokeStyle = '#1C1C1E';
      ctx.lineWidth = 1.4;
      ctx.strokeRect(tx, ty, tw, th);

      ctx.lineWidth = 0.8;
      const r1 = ty + th * 0.45;
      const r2 = ty + th * 0.74;
      const c1 = tx + tw * 0.56;
      const c2 = tx + tw * 0.78;
      ctx.beginPath();
      ctx.moveTo(tx, r1);
      ctx.lineTo(tx + tw, r1);
      ctx.moveTo(tx, r2);
      ctx.lineTo(tx + tw, r2);
      ctx.moveTo(c1, r1);
      ctx.lineTo(c1, ty + th);
      ctx.moveTo(c2, r1);
      ctx.lineTo(c2, ty + th);
      ctx.stroke();

      const fsTitle = Math.max(9.5, Math.min(13, 5.2 * fitScale));
      const fsMeta = Math.max(7.2, Math.min(9.5, 3.1 * fitScale));
      ctx.fillStyle = '#1C1C1E';
      ctx.textBaseline = 'middle';
      ctx.font = `700 ${fsTitle}px system-ui, -apple-system, sans-serif`;
      ctx.fillText(this.paperTitle, tx + 6, ty + th * 0.23);

      ctx.font = `600 ${fsMeta}px system-ui, -apple-system, sans-serif`;
      ctx.fillText(`Digambar: ${this.paperLayout.drawn_by}`, tx + 6, (r1 + r2) * 0.5);
      ctx.fillText(`Skala 1:${this.paperLayout.scale_denom}`, c1 + 5, (r1 + r2) * 0.5);
      ctx.fillText(this.paperSize, c2 + 5, (r1 + r2) * 0.5);

      const projLabel =
        this.projectionAngle === 'first_angle_iso_sni' ? 'ISO/SNI (E)' : 'ANSI (A)';
      ctx.fillText(`No: ${this.paperLayout.drawing_no}`, tx + 6, (r2 + ty + th) * 0.5);
      ctx.fillText(projLabel, c1 + 5, (r2 + ty + th) * 0.5);
      ctx.fillText(`Rev ${this.paperLayout.revision}`, c2 + 5, (r2 + ty + th) * 0.5);
    }

    // Small paper readout badge top-left (auto-sized above sheet)
    const badgeText = `KERTAS ${this.paperSize} (${sheetW}×${sheetH}) • 1:${this.paperLayout.scale_denom}`;
    ctx.font = '600 10.5px ui-monospace, SFMono-Regular, monospace';
    const badgeW = ctx.measureText(badgeText).width + 18;
    ctx.fillStyle = 'rgba(28,28,30,0.82)';
    ctx.beginPath();
    ctx.roundRect(12, 8, badgeW, 22, 4);
    ctx.fill();
    ctx.fillStyle = '#FFFFFF';
    ctx.textBaseline = 'middle';
    ctx.fillText(badgeText, 21, 19.5);
    ctx.restore();
  }

  private dashPattern(lt?: LineType): number[] {
    switch (lt) {
      case 'dashed':
      case 'hidden':
        return [8, 5];
      case 'dash_dot':
        return [10, 4, 2, 4];
      case 'center':
        return [14, 4, 3, 4];
      case 'dotted':
        return [2, 4];
      default:
        return [];
    }
  }

  private resolveLayerColor(
    c: { r: number; g: number; b: number; a: number },
    isCanvasDark: boolean,
  ): string {
    const isDefaultInk = c.r === 28 && c.g === 28 && c.b === 30;
    if (isCanvasDark && isDefaultInk) {
      return '#E8ECF1';
    }
    return `rgba(${c.r}, ${c.g}, ${c.b}, ${c.a / 255})`;
  }

  private chooseAdaptiveGridStep(): { minorStep: number; majorEvery: number } {
    // Target ~18–45 CSS px between minor lines so grid stays clean at every zoom.
    const targetMinorMm = 26 / Math.max(1e-4, this.zoom);
    const exp = Math.floor(Math.log10(targetMinorMm));
    const base = Math.pow(10, exp);
    const frac = targetMinorMm / base;
    let minorStep = base;
    let majorEvery = 5;
    if (frac <= 1.4) {
      minorStep = base;
      majorEvery = 5;
    } else if (frac <= 3.0) {
      minorStep = 2 * base;
      majorEvery = 5;
    } else if (frac <= 7.0) {
      minorStep = 5 * base;
      majorEvery = 10;
    } else {
      minorStep = 10 * base;
      majorEvery = 5;
    }
    return { minorStep, majorEvery };
  }

  private getVisiblePlaneBounds(minorStep: number): {
    minX: number;
    maxX: number;
    minY: number;
    maxY: number;
  } {
    const corners = [
      this.unprojectPlane(0, 0),
      this.unprojectPlane(this.width, 0),
      this.unprojectPlane(0, this.height),
      this.unprojectPlane(this.width, this.height),
    ];
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const c of corners) {
      if (Number.isFinite(c.x) && Number.isFinite(c.y)) {
        minX = Math.min(minX, c.x);
        maxX = Math.max(maxX, c.x);
        minY = Math.min(minY, c.y);
        maxY = Math.max(maxY, c.y);
      }
    }
    if (!Number.isFinite(minX)) {
      return { minX: -200, maxX: 200, minY: -200, maxY: 200 };
    }
    // Clamp span in extreme iso grazing angles while keeping wide coverage
    const maxCells = 80;
    const halfSpan = minorStep * maxCells;
    return {
      minX: Math.max(minX - minorStep, -halfSpan),
      maxX: Math.min(maxX + minorStep, halfSpan),
      minY: Math.max(minY - minorStep, -halfSpan),
      maxY: Math.min(maxY + minorStep, halfSpan),
    };
  }

  private unprojectPlane(sx: number, sy: number): { x: number; y: number } {
    const u = (sx - (this.width * 0.5 + this.panX)) / Math.max(1e-4, this.zoom);
    const v = -(sy - (this.height * 0.5 + this.panY)) / Math.max(1e-4, this.zoom);
    const b = getBasis(this.viewPreset);
    if (this.viewPreset === 'iso') {
      const det = b.right.x * b.up.y - b.right.y * b.up.x;
      if (Math.abs(det) > 1e-8) {
        return {
          x: (u * b.up.y - b.right.y * v) / det,
          y: (b.right.x * v - u * b.up.x) / det,
        };
      }
    }
    return { x: u, y: v };
  }

  private snapCrisp(v: number): number {
    return Math.round(v) + 0.5;
  }

  private drawGrid(ctx: CanvasRenderingContext2D): void {
    const { minorStep, majorEvery } = this.chooseAdaptiveGridStep();
    const majorStep = minorStep * majorEvery;
    const isIso = this.viewPreset === 'iso';

    // In iso mode, keep a balanced square drafting grid centered around the visible area
    // with smooth radial edge fade so lines dissolve elegantly into the canvas.
    let minX: number;
    let maxX: number;
    let minY: number;
    let maxY: number;
    if (isIso) {
      const isoExtent = majorStep * 6;
      minX = -isoExtent;
      maxX = isoExtent;
      minY = -isoExtent;
      maxY = isoExtent;
    } else {
      const bounds = this.getVisiblePlaneBounds(minorStep);
      minX = Math.floor(bounds.minX / minorStep) * minorStep;
      maxX = Math.ceil(bounds.maxX / minorStep) * minorStep;
      minY = Math.floor(bounds.minY / minorStep) * minorStep;
      maxY = Math.ceil(bounds.maxY / minorStep) * minorStep;
    }

    const dark = this.isDark(this.tokens.canvas);
    const ortho = !isIso;

    ctx.save();
    const drawPass = (isMajor: boolean) => {
      ctx.beginPath();
      ctx.strokeStyle = isMajor ? this.tokens.gridMajor : this.tokens.gridMinor;
      ctx.globalAlpha = isMajor ? (dark ? 0.92 : 0.95) : dark ? 0.72 : 0.85;
      ctx.lineWidth = isMajor ? 1 : 0.75;

      const step = isMajor ? majorStep : minorStep;
      const startX = Math.floor(minX / step) * step;
      const startY = Math.floor(minY / step) * step;

      for (let x = startX; x <= maxX + step * 0.1; x += step) {
        const idx = Math.round(x / minorStep);
        if (idx === 0) continue; // Origin axis drawn by drawPlaneAxes
        if (!isMajor && idx % majorEvery === 0) continue;
        const [sx1, sy1] = this.project(x, minY, 0);
        const [sx2, sy2] = this.project(x, maxY, 0);
        if (ortho) {
          const cx = this.snapCrisp(sx1);
          ctx.moveTo(cx, Math.round(sy1));
          ctx.lineTo(cx, Math.round(sy2));
        } else {
          ctx.moveTo(sx1, sy1);
          ctx.lineTo(sx2, sy2);
        }
      }

      for (let y = startY; y <= maxY + step * 0.1; y += step) {
        const idy = Math.round(y / minorStep);
        if (idy === 0) continue; // Origin axis drawn by drawPlaneAxes
        if (!isMajor && idy % majorEvery === 0) continue;
        const [sx1, sy1] = this.project(minX, y, 0);
        const [sx2, sy2] = this.project(maxX, y, 0);
        if (ortho) {
          const cy = this.snapCrisp(sy1);
          ctx.moveTo(Math.round(sx1), cy);
          ctx.lineTo(Math.round(sx2), cy);
        } else {
          ctx.moveTo(sx1, sy1);
          ctx.lineTo(sx2, sy2);
        }
      }
      ctx.stroke();
    };

    // Draw minor first, then crisp major hierarchy on top
    drawPass(false);
    drawPass(true);

    // Smooth radial edge fade for iso / 3D drafting plane
    if (isIso) {
      const [ox, oy] = this.project(0, 0, 0);
      const outer = Math.max(this.width, this.height) * 0.62;
      const inner = outer * 0.42;
      const fade = ctx.createRadialGradient(ox, oy, inner, ox, oy, outer);
      fade.addColorStop(0, this.hexWithAlpha(this.tokens.canvas, 0));
      fade.addColorStop(1, this.hexWithAlpha(this.tokens.canvas, 0.92));
      ctx.globalAlpha = 1;
      ctx.fillStyle = fade;
      ctx.fillRect(0, 0, this.width, this.height);
    }

    ctx.restore();
  }

  private hexWithAlpha(hex: string, alpha: number): string {
    const clean = hex.trim().replace('#', '');
    if (!/^[0-9a-fA-F]{6}$/.test(clean)) return `rgba(248, 249, 250, ${alpha})`;
    const r = Number.parseInt(clean.slice(0, 2), 16);
    const g = Number.parseInt(clean.slice(2, 4), 16);
    const b = Number.parseInt(clean.slice(4, 6), 16);
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }

  private drawPlaneAxes(ctx: CanvasRenderingContext2D): void {
    const { minorStep, majorEvery } = this.chooseAdaptiveGridStep();
    const isIso = this.viewPreset === 'iso';
    const ortho = !isIso;
    const majorStep = minorStep * majorEvery;
    const span = isIso ? majorStep * 6 : Math.max(this.width, this.height) / Math.max(1e-4, this.zoom);

    const drawAxis = (
      x1: number,
      y1: number,
      z1: number,
      x2: number,
      y2: number,
      z2: number,
      color: string,
      alpha: number,
    ) => {
      const [sx1, sy1] = this.project(x1, y1, z1);
      const [sx2, sy2] = this.project(x2, y2, z2);
      ctx.beginPath();
      ctx.strokeStyle = color;
      ctx.globalAlpha = alpha;
      ctx.lineWidth = 1.15;
      if (ortho && Math.abs(sy1 - sy2) < 0.01) {
        const y = this.snapCrisp(sy1);
        ctx.moveTo(0, y);
        ctx.lineTo(this.width, y);
      } else if (ortho && Math.abs(sx1 - sx2) < 0.01) {
        const x = this.snapCrisp(sx1);
        ctx.moveTo(x, 0);
        ctx.lineTo(x, this.height);
      } else {
        ctx.moveTo(sx1, sy1);
        ctx.lineTo(sx2, sy2);
      }
      ctx.stroke();
    };

    ctx.save();
    // Standard CAD RGB axes extending cleanly across origin (0,0)
    const dark = this.isDark(this.tokens.canvas);
    const axisAlpha = dark ? 0.68 : 0.62;
    drawAxis(-span, 0, 0, span, 0, 0, this.tokens.axisX, axisAlpha);
    if (this.viewPreset !== 'front') {
      drawAxis(0, -span, 0, 0, span, 0, this.tokens.axisY, axisAlpha);
    }
    if (this.viewPreset === 'iso' || this.viewPreset === 'front' || this.viewPreset === 'right') {
      const zSpan = this.viewPreset === 'iso' ? majorStep * 3.5 : span;
      drawAxis(0, 0, -zSpan * (isIso ? 0.25 : 1), 0, 0, zSpan, this.tokens.axisZ, axisAlpha * (isIso ? 0.9 : 1));
    }

    // Crisp origin (0,0) marker
    const [ox, oy] = this.project(0, 0, 0);
    const cx = ortho ? this.snapCrisp(ox) : ox;
    const cy = ortho ? this.snapCrisp(oy) : oy;
    ctx.globalAlpha = 0.9;
    ctx.fillStyle = this.tokens.canvas;
    ctx.beginPath();
    ctx.arc(cx, cy, 4, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = dark ? '#CBD5E1' : '#334155';
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.arc(cx, cy, 4, 0, Math.PI * 2);
    ctx.stroke();

    const label = '(0,0)';
    ctx.font = '600 9.5px ui-monospace, SFMono-Regular, monospace';
    const lx = cx + 7;
    const ly = cy + 7;
    const lw = ctx.measureText(label).width;
    ctx.globalAlpha = 0.82;
    ctx.fillStyle = this.tokens.canvas;
    ctx.fillRect(lx - 2, ly - 1, lw + 4, 12);
    ctx.globalAlpha = 1;
    ctx.fillStyle = dark ? 'rgba(203,213,225,0.78)' : 'rgba(51,65,85,0.78)';
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
    ctx.fillText(label, lx, ly);
    ctx.restore();
  }

  private drawSceneGeometry(ctx: CanvasRenderingContext2D, forceLight: boolean): void {
    if (!this.scene) return;
    const isCanvasDark = forceLight ? false : this.isDark(this.tokens.canvas);

    ctx.save();
    for (const seg of this.scene.segments) {
      const isSelected = seg.entity_id === this.selectedEntityId;
      const isSecondary = seg.entity_id === this.secondaryEntityId;
      const [x1, y1] = this.project(seg.start_gpu[0], seg.start_gpu[1], seg.start_gpu[2]);
      const [x2, y2] = this.project(seg.end_gpu[0], seg.end_gpu[1], seg.end_gpu[2]);

      ctx.beginPath();
      ctx.setLineDash(this.dashPattern(seg.linetype));
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      if (isSelected) {
        ctx.strokeStyle = this.tokens.highlight;
        ctx.lineWidth = 2.8;
      } else if (isSecondary) {
        ctx.strokeStyle = '#D97706';
        ctx.lineWidth = 2.6;
      } else if (this.previewActive) {
        ctx.strokeStyle = this.tokens.highlight;
        ctx.lineWidth = 1.8;
      } else {
        ctx.strokeStyle = this.resolveLayerColor(seg.color, isCanvasDark);
        ctx.lineWidth = Math.max(1.25, seg.lineweight_mm * 5.0);
      }
      ctx.lineCap = 'round';
      ctx.stroke();
    }
    ctx.restore();
  }

  private drawSceneTexts(ctx: CanvasRenderingContext2D, forceLight: boolean): void {
    const texts = this.scene?.texts;
    if (!texts || texts.length === 0) return;
    const isCanvasDark = forceLight ? false : this.isDark(this.tokens.canvas);
    const backing = forceLight ? '#FFFFFF' : this.tokens.canvas;

    ctx.save();
    for (const txt of texts) {
      const [tx, ty] = this.project(txt.position_gpu[0], txt.position_gpu[1], txt.position_gpu[2]);
      const pxHeight = Math.max(9.5, Math.min(26, txt.height_mm * this.zoom * 0.95));
      ctx.save();
      ctx.translate(tx, ty);
      ctx.rotate(-txt.rotation_rad);
      ctx.font = `600 ${pxHeight}px system-ui, -apple-system, sans-serif`;
      const tw = ctx.measureText(txt.text).width;
      ctx.fillStyle = backing;
      ctx.globalAlpha = 0.86;
      ctx.fillRect(-tw * 0.5 - 3, -pxHeight * 0.58, tw + 6, pxHeight * 1.16);
      ctx.globalAlpha = 1;
      ctx.fillStyle = this.resolveLayerColor(txt.color, isCanvasDark);
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(txt.text, 0, 0);
      ctx.restore();
    }
    ctx.restore();
  }

  private drawOsnapMarker(ctx: CanvasRenderingContext2D): void {
    if (!this.osnapEnabled || !this.activeSnap) return;
    const [sx, sy] = this.project(this.activeSnap.point.x, this.activeSnap.point.y, 0);
    ctx.save();
    ctx.strokeStyle = '#16A34A';
    ctx.fillStyle = '#16A34A';
    ctx.lineWidth = 1.8;

    const r = 6;
    switch (this.activeSnap.kind) {
      case 'endpoint':
        ctx.strokeRect(sx - r, sy - r, r * 2, r * 2);
        break;
      case 'midpoint':
        ctx.beginPath();
        ctx.moveTo(sx, sy - r - 1);
        ctx.lineTo(sx + r + 1, sy + r);
        ctx.lineTo(sx - r - 1, sy + r);
        ctx.closePath();
        ctx.stroke();
        break;
      case 'center':
        ctx.beginPath();
        ctx.arc(sx, sy, r, 0, Math.PI * 2);
        ctx.stroke();
        break;
      case 'quadrant':
        ctx.beginPath();
        ctx.moveTo(sx, sy - r - 1);
        ctx.lineTo(sx + r + 1, sy);
        ctx.lineTo(sx, sy + r + 1);
        ctx.lineTo(sx - r - 1, sy);
        ctx.closePath();
        ctx.stroke();
        break;
      case 'intersection':
        ctx.beginPath();
        ctx.moveTo(sx - r, sy - r);
        ctx.lineTo(sx + r, sy + r);
        ctx.moveTo(sx + r, sy - r);
        ctx.lineTo(sx - r, sy + r);
        ctx.stroke();
        break;
      default:
        ctx.beginPath();
        ctx.arc(sx, sy, 4, 0, Math.PI * 2);
        ctx.stroke();
    }

    ctx.font = '700 9.5px ui-monospace, SFMono-Regular, monospace';
    ctx.fillText(this.activeSnap.kind.toUpperCase(), sx + 9, sy - 9);
    ctx.restore();
  }

  private applyConstraints(raw: { x: number; y: number }): { x: number; y: number } {
    if (this.osnapEnabled && this.activeSnap) {
      return { ...this.activeSnap.point };
    }
    if (!this.anchorWorld) return raw;
    if (this.orthoEnabled) {
      const dx = Math.abs(raw.x - this.anchorWorld.x);
      const dy = Math.abs(raw.y - this.anchorWorld.y);
      return dx >= dy
        ? { x: raw.x, y: this.anchorWorld.y }
        : { x: this.anchorWorld.x, y: raw.y };
    }
    if (this.polarEnabled) {
      const dx = raw.x - this.anchorWorld.x;
      const dy = raw.y - this.anchorWorld.y;
      const len = Math.hypot(dx, dy);
      if (len > 1e-3) {
        const step = Math.PI / 4; // 45° polar tracking
        const ang = Math.atan2(dy, dx);
        const snapped = Math.round(ang / step) * step;
        if (Math.abs(ang - snapped) < 0.14) {
          return {
            x: this.anchorWorld.x + len * Math.cos(snapped),
            y: this.anchorWorld.y + len * Math.sin(snapped),
          };
        }
      }
    }
    return raw;
  }

  private drawActivePreview(ctx: CanvasRenderingContext2D): void {
    this.drawOsnapMarker(ctx);
    if (!DRAW_TOOLS.has(this.tool)) return;

    const a = this.anchorWorld;
    const b = this.hoverWorld;
    if (!a) {
      const [hx, hy] = this.project(b.x, b.y, 0);
      ctx.beginPath();
      ctx.strokeStyle = this.tokens.highlight;
      ctx.lineWidth = 1.25;
      ctx.arc(hx, hy, 4.5, 0, Math.PI * 2);
      ctx.stroke();
      return;
    }

    ctx.save();
    ctx.strokeStyle = this.tokens.highlight;
    ctx.lineWidth = 1.8;
    ctx.setLineDash([6, 4]);

    let labelText = '';
    const [bx, by] = this.project(b.x, b.y, 0);
    if (this.tool === 'line' || this.tool === 'polyline' || this.tool === 'spline') {
      ctx.beginPath();
      if (this.multiPoints.length > 0) {
        this.multiPoints.forEach((pt, idx) => {
          const [px, py] = this.project(pt.x, pt.y, 0);
          if (idx === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        });
        ctx.lineTo(bx, by);
      } else {
        const [ax, ay] = this.project(a.x, a.y, 0);
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
      }
      ctx.stroke();
      const len = Math.hypot(b.x - a.x, b.y - a.y);
      labelText = `L = ${formatMm(len, this.displayUnit, 2)}`;
    } else if (this.tool === 'circle' || this.tool === 'polygon') {
      const radius = Math.hypot(b.x - a.x, b.y - a.y);
      const segs = this.tool === 'polygon' ? 6 : 48;
      ctx.beginPath();
      for (let i = 0; i <= segs; i++) {
        const ang = (i * Math.PI * 2) / segs;
        const [px, py] = this.project(
          a.x + Math.cos(ang) * radius,
          a.y + Math.sin(ang) * radius,
          0,
        );
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.stroke();
      labelText = `R = ${formatMm(radius, this.displayUnit, 2)}`;
    } else if (this.tool === 'ellipse') {
      const rx = Math.max(1, Math.abs(b.x - a.x));
      const ry = Math.max(1, Math.abs(b.y - a.y));
      ctx.beginPath();
      for (let i = 0; i <= 48; i++) {
        const ang = (i * Math.PI * 2) / 48;
        const [px, py] = this.project(a.x + Math.cos(ang) * rx, a.y + Math.sin(ang) * ry, 0);
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.stroke();
      labelText = `${rx.toFixed(0)} × ${ry.toFixed(0)}`;
    } else if (this.tool === 'arc') {
      if (!this.arcRadiusPt) {
        const [ax, ay] = this.project(a.x, a.y, 0);
        ctx.beginPath();
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
        ctx.stroke();
        labelText = `R = ${formatMm(Math.hypot(b.x - a.x, b.y - a.y), this.displayUnit, 1)}`;
      } else {
        const r = Math.hypot(this.arcRadiusPt.x - a.x, this.arcRadiusPt.y - a.y);
        const startA = Math.atan2(this.arcRadiusPt.y - a.y, this.arcRadiusPt.x - a.x);
        const endA = Math.atan2(b.y - a.y, b.x - a.x);
        const sweep = ((endA - startA) % (Math.PI * 2) + Math.PI * 2) % (Math.PI * 2) || Math.PI * 2;
        ctx.beginPath();
        for (let i = 0; i <= 32; i++) {
          const ang = startA + (sweep * i) / 32;
          const [px, py] = this.project(a.x + Math.cos(ang) * r, a.y + Math.sin(ang) * r, 0);
          if (i === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        }
        ctx.stroke();
        labelText = `∠ ${((sweep * 180) / Math.PI).toFixed(1)}°`;
      }
    }
    ctx.restore();

    if (labelText) {
      ctx.save();
      ctx.font = '600 11px ui-monospace, SFMono-Regular, monospace';
      const padX = 7;
      const w = ctx.measureText(labelText).width + padX * 2;
      ctx.fillStyle = this.tokens.highlight;
      ctx.beginPath();
      ctx.roundRect(bx + 12, by - 26, w, 20, 4);
      ctx.fill();
      ctx.fillStyle = '#FFFFFF';
      ctx.fillText(labelText, bx + 12 + padX, by - 12);
      ctx.restore();
    }
  }

  /** Original crisp isometric ViewCube in top-right corner (`TOP`, `FRONT`, `RIGHT`). */
  private drawViewCube(ctx: CanvasRenderingContext2D): void {
    const cx = this.width - 74;
    const cy = 66;
    const r = 40;
    const dx = r * 0.866;
    const dy = r * 0.5;

    const topPts: Array<[number, number]> = [
      [cx, cy - r],
      [cx + dx, cy - dy],
      [cx, cy],
      [cx - dx, cy - dy],
    ];
    const frontPts: Array<[number, number]> = [
      [cx - dx, cy - dy],
      [cx, cy],
      [cx, cy + r],
      [cx - dx, cy + dy],
    ];
    const rightPts: Array<[number, number]> = [
      [cx, cy],
      [cx + dx, cy - dy],
      [cx + dx, cy + dy],
      [cx, cy + r],
    ];

    this.cubeRegions = [
      { preset: 'top', points: topPts },
      { preset: 'front', points: frontPts },
      { preset: 'right', points: rightPts },
    ];

    const dark = this.isDark(this.tokens.canvas);
    ctx.save();
    // Soft ground shadow
    ctx.fillStyle = dark ? 'rgba(0,0,0,0.34)' : 'rgba(60,65,75,0.12)';
    ctx.beginPath();
    ctx.ellipse(cx, cy + r + 8, dx * 0.88, 6.5, 0, 0, Math.PI * 2);
    ctx.fill();

    const drawFace = (
      pts: Array<[number, number]>,
      preset: ViewPreset,
      label: string,
      baseFill: string,
      textMatrix: [number, number, number, number],
    ) => {
      const isActive = this.viewPreset === preset;
      const isHover = this.hoveredCubeFace === preset;
      ctx.beginPath();
      pts.forEach(([x, y], idx) => (idx === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
      ctx.closePath();
      ctx.fillStyle = isHover || isActive ? (dark ? '#4B647D' : '#CAD6E4') : baseFill;
      ctx.fill();
      ctx.strokeStyle = isActive ? this.tokens.highlight : dark ? '#6E7A89' : '#7E8A98';
      ctx.lineWidth = isActive ? 1.8 : 1.05;
      ctx.stroke();

      const lx = pts.reduce((acc, p) => acc + p[0], 0) / pts.length;
      const ly = pts.reduce((acc, p) => acc + p[1], 0) / pts.length;
      ctx.save();
      ctx.translate(lx, ly);
      ctx.transform(textMatrix[0], textMatrix[1], textMatrix[2], textMatrix[3], 0, 0);
      ctx.fillStyle = dark ? '#ECF0F5' : '#2C3440';
      ctx.font = '700 8.5px system-ui, -apple-system, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(label, 0, 0);
      ctx.restore();
    };

    // Isometric affine projection for crisp, non-overlapping face typography
    drawFace(topPts, 'top', 'TOP', dark ? '#3D4856' : '#E6ECF2', [0.866, 0.5, -0.866, 0.5]);
    drawFace(frontPts, 'front', 'FRONT', dark ? '#323C48' : '#CFD8E2', [0.82, 0.47, 0, 0.94]);
    drawFace(rightPts, 'right', 'RIGHT', dark ? '#2A333E' : '#BCC8D5', [0.82, -0.47, 0, 0.94]);

    // Active view label below cube
    ctx.fillStyle = dark ? '#98A4B3' : '#586472';
    ctx.font = '700 9px system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.fillText(this.viewPreset.toUpperCase(), cx, cy + r + 19);
    ctx.restore();
  }

  /** Original bottom-left Z-up UCS Coordinate Triad. */
  private drawTriad(ctx: CanvasRenderingContext2D): void {
    const ox = 46;
    const oy = this.height - 46;
    const len = 30;
    const b = getBasis(this.viewPreset);

    const axes: Array<{ label: string; dir: Vec3; color: string }> = [
      { label: 'X', dir: { x: 1, y: 0, z: 0 }, color: this.tokens.axisX },
      { label: 'Y', dir: { x: 0, y: 1, z: 0 }, color: this.tokens.axisY },
      { label: 'Z', dir: { x: 0, y: 0, z: 1 }, color: this.tokens.axisZ },
    ];

    ctx.save();
    for (const axis of axes) {
      const ex = ox + dot(axis.dir, b.right) * len;
      const ey = oy - dot(axis.dir, b.up) * len;
      if (Math.hypot(ex - ox, ey - oy) < 2) continue;

      ctx.beginPath();
      ctx.strokeStyle = axis.color;
      ctx.lineWidth = 2.1;
      ctx.lineCap = 'round';
      ctx.moveTo(ox, oy);
      ctx.lineTo(ex, ey);
      ctx.stroke();

      // Tiny arrowhead
      const ang = Math.atan2(ey - oy, ex - ox);
      ctx.beginPath();
      ctx.moveTo(ex, ey);
      ctx.lineTo(ex - Math.cos(ang - 0.45) * 6, ey - Math.sin(ang - 0.45) * 6);
      ctx.lineTo(ex - Math.cos(ang + 0.45) * 6, ey - Math.sin(ang + 0.45) * 6);
      ctx.closePath();
      ctx.fillStyle = axis.color;
      ctx.fill();

      // Axis label
      ctx.font = '700 11px system-ui, -apple-system, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillStyle = this.isDark(this.tokens.canvas) ? '#DCE2E8' : '#2C3440';
      ctx.fillText(axis.label, ox + dot(axis.dir, b.right) * (len + 12), oy - dot(axis.dir, b.up) * (len + 12));
    }
    ctx.restore();
  }

  private hitCube(sx: number, sy: number): ViewPreset | null {
    for (const region of this.cubeRegions) {
      if (this.pointInPoly(sx, sy, region.points)) {
        return region.preset;
      }
    }
    return null;
  }

  private pointInPoly(x: number, y: number, pts: Array<[number, number]>): boolean {
    let inside = false;
    for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
      const [xi, yi] = pts[i];
      const [xj, yj] = pts[j];
      const intersect = yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi + 1e-9) + xi;
      if (intersect) inside = !inside;
    }
    return inside;
  }

  private hitEntity(sx: number, sy: number): string | null {
    if (!this.scene) return null;
    let bestId: string | null = null;
    let bestDist = 8.5;

    for (const seg of this.scene.segments) {
      const [x1, y1] = this.project(seg.start_gpu[0], seg.start_gpu[1], seg.start_gpu[2]);
      const [x2, y2] = this.project(seg.end_gpu[0], seg.end_gpu[1], seg.end_gpu[2]);
      const d = this.distToSegment(sx, sy, x1, y1, x2, y2);
      if (d < bestDist) {
        bestDist = d;
        bestId = seg.entity_id;
      }
    }
    return bestId;
  }

  private distToSegment(
    px: number,
    py: number,
    x1: number,
    y1: number,
    x2: number,
    y2: number,
  ): number {
    const dx = x2 - x1;
    const dy = y2 - y1;
    const lenSq = dx * dx + dy * dy;
    if (lenSq < 1e-6) return Math.hypot(px - x1, py - y1);
    const t = Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / lenSq));
    return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
  }

  private isDark(hex: string): boolean {
    const c = hex.replace('#', '');
    if (c.length !== 6) return false;
    const r = Number.parseInt(c.slice(0, 2), 16) / 255;
    const g = Number.parseInt(c.slice(2, 4), 16) / 255;
    const b = Number.parseInt(c.slice(4, 6), 16) / 255;
    return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.45;
  }

  private bindEvents(): void {
    this.canvas.addEventListener('contextmenu', (e) => e.preventDefault());

    this.canvas.addEventListener('pointerdown', (e) => {
      this.canvas.setPointerCapture(e.pointerId);
      const rect = this.canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;

      this.activePointers.set(e.pointerId, { x: sx, y: sy });
      if (this.activePointers.size === 2) {
        const pts = Array.from(this.activePointers.values());
        this.lastPinchDist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
        return;
      }

      const cubeHit = this.hitCube(sx, sy);
      if (cubeHit) {
        const nextPreset = cubeHit === this.viewPreset ? 'iso' : cubeHit;
        this.setViewPreset(nextPreset);
        this.callbacks.onViewChange(nextPreset);
        return;
      }

      // Middle/right click, Shift+click, or Select tool drag pans viewport
      if (e.button === 1 || e.button === 2 || e.shiftKey) {
        this.isPanning = true;
        this.lastPointerX = sx;
        this.lastPointerY = sy;
        return;
      }

      const rawWorld = this.unprojectToPlane(sx, sy);
      const world = this.applyConstraints(rawWorld);

      if (DRAW_TOOLS.has(this.tool)) {
        if (this.tool === 'polyline' || this.tool === 'spline') {
          this.multiPoints.push(world);
          this.anchorWorld = world;
          this.hoverWorld = world;
          this.scheduleRender();
          return;
        }
        if (this.tool === 'arc') {
          if (!this.anchorWorld) {
            this.anchorWorld = world;
          } else if (!this.arcRadiusPt) {
            this.arcRadiusPt = world;
          } else {
            const c = this.anchorWorld;
            const r = Math.hypot(this.arcRadiusPt.x - c.x, this.arcRadiusPt.y - c.y);
            const sa = Math.atan2(this.arcRadiusPt.y - c.y, this.arcRadiusPt.x - c.x);
            const ea = Math.atan2(world.y - c.y, world.x - c.x);
            if (r > 1e-4) {
              this.callbacks.onCommitEntity(
                { type: 'arc2_d', center: c, radius_mm: r, start_angle_rad: sa, end_angle_rad: ea },
                `Arc R=${r.toFixed(1)}`,
              );
            }
            this.anchorWorld = null;
            this.arcRadiusPt = null;
          }
          this.scheduleRender();
          return;
        }
        if (!this.anchorWorld) {
          this.anchorWorld = world;
          this.hoverWorld = world;
          this.scheduleRender();
        } else {
          const a = this.anchorWorld;
          if (this.tool === 'line') {
            if (Math.hypot(world.x - a.x, world.y - a.y) > 1e-4) {
              this.callbacks.onCommitLine(a.x, a.y, world.x, world.y);
            }
          } else if (this.tool === 'circle') {
            const radius = Math.hypot(world.x - a.x, world.y - a.y);
            if (radius > 1e-4) {
              this.callbacks.onCommitCircle(a.x, a.y, radius);
            }
          } else if (this.tool === 'ellipse') {
            const rx = Math.abs(world.x - a.x);
            const ry = Math.abs(world.y - a.y);
            if (rx > 1e-4 && ry > 1e-4) {
              this.callbacks.onCommitEntity(
                { type: 'ellipse2_d', center: a, rx_mm: rx, ry_mm: ry, rotation_rad: 0 },
                `Ellipse ${rx.toFixed(1)}×${ry.toFixed(1)}`,
              );
            }
          } else if (this.tool === 'polygon') {
            const r = Math.hypot(world.x - a.x, world.y - a.y);
            if (r > 1e-4) {
              this.callbacks.onCommitEntity(
                { type: 'polygon2_d', center: a, radius_mm: r, sides: 6, rotation_rad: 0 },
                `Polygon (6) R=${r.toFixed(1)}`,
              );
            }
          }
          this.anchorWorld = null;
          this.scheduleRender();
        }
        return;
      }

      if (MODIFY_TOOLS.has(this.tool)) {
        const hit = this.hitEntity(sx, sy);
        this.callbacks.onModifyClick(hit, world);
        return;
      }

      if (this.tool === 'delete' || this.tool === 'select') {
        const hit = this.hitEntity(sx, sy);
        if (hit && this.tool === 'delete') {
          this.callbacks.onClickEntity(hit);
          return;
        }
        if (this.tool === 'select') {
          if (hit) {
            this.selectedEntityId = hit;
            this.callbacks.onClickEntity(hit);
            this.scheduleRender();
          } else {
            this.pointerDown = true;
            this.isPanning = true;
            this.lastPointerX = sx;
            this.lastPointerY = sy;
            this.canvas.style.cursor = 'grabbing';
          }
        }
      }
    });

    this.canvas.addEventListener('dblclick', () => {
      if (this.tool === 'polyline' || this.tool === 'spline') {
        this.finishMultiPoint();
      }
    });

    this.canvas.addEventListener('pointermove', (e) => {
      const rect = this.canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;

      if (this.activePointers.has(e.pointerId)) {
        this.activePointers.set(e.pointerId, { x: sx, y: sy });
      }
      // Touch pinch-zoom
      if (this.activePointers.size === 2) {
        const pts = Array.from(this.activePointers.values());
        const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
        if (this.lastPinchDist > 10) {
          this.zoom = Math.max(0.25, Math.min(25, this.zoom * (dist / this.lastPinchDist)));
          this.scheduleRender();
        }
        this.lastPinchDist = dist;
        return;
      }

      const prevHoverCube = this.hoveredCubeFace;
      this.hoveredCubeFace = this.hitCube(sx, sy);
      if (prevHoverCube !== this.hoveredCubeFace) {
        this.canvas.style.cursor = this.hoveredCubeFace
          ? 'pointer'
          : DRAW_TOOLS.has(this.tool)
            ? 'crosshair'
            : this.tool === 'delete'
              ? 'not-allowed'
              : MODIFY_TOOLS.has(this.tool)
                ? 'cell'
                : 'grab';
        this.scheduleRender();
      }

      if (this.isPanning) {
        this.panX += sx - this.lastPointerX;
        this.panY += sy - this.lastPointerY;
        this.lastPointerX = sx;
        this.lastPointerY = sy;
        this.scheduleRender();
        return;
      }

      const rawWorld = this.unprojectToPlane(sx, sy);
      const origin = this.scene?.origin_offset_mm ?? { x: 0, y: 0, z: 0 };

      // Async Rust OSNAP lookup when drawing/modifying
      if (this.osnapEnabled && (DRAW_TOOLS.has(this.tool) || MODIFY_TOOLS.has(this.tool)) && !this.snapQueryBusy) {
        this.snapQueryBusy = true;
        const radiusMm = Math.max(6, 14 / this.zoom);
        fetch('/api/snap', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            cursor: { x: origin.x + rawWorld.x, y: origin.y + rawWorld.y },
            radius_mm: radiusMm,
          }),
        })
          .then((r) => (r.ok ? r.json() : null))
          .then((data: { snap: SnapCandidate | null } | null) => {
            this.activeSnap = data?.snap ?? null;
            this.scheduleRender();
          })
          .catch(() => {
            this.activeSnap = null;
          })
          .finally(() => {
            this.snapQueryBusy = false;
          });
      }

      const world = this.applyConstraints(rawWorld);
      this.hoverWorld = world;
      this.callbacks.onCursorMove(
        origin.x + world.x,
        origin.y + world.y,
        origin.z,
        this.activeSnap?.kind,
      );
      if (DRAW_TOOLS.has(this.tool)) {
        this.scheduleRender();
      }
    });

    const endPointer = (e: PointerEvent) => {
      this.activePointers.delete(e.pointerId);
      if (this.activePointers.size < 2) this.lastPinchDist = 0;
      this.pointerDown = false;
      this.isPanning = false;
      if (this.tool === 'select') this.canvas.style.cursor = 'grab';
    };
    this.canvas.addEventListener('pointerup', endPointer);
    this.canvas.addEventListener('pointercancel', endPointer);

    this.canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const factor = e.deltaY < 0 ? 1.12 : 0.89;
        const rect = this.canvas.getBoundingClientRect();
        const mx = e.clientX - rect.left - this.width * 0.5 - this.panX;
        const my = e.clientY - rect.top - this.height * 0.52 - this.panY;
        const prevZoom = this.zoom;
        this.zoom = Math.max(0.25, Math.min(25, this.zoom * factor));
        const ratio = this.zoom / prevZoom;
        this.panX -= mx * (ratio - 1);
        this.panY -= my * (ratio - 1);
        this.scheduleRender();
      },
      { passive: false },
    );

    void this.pointerDown;
  }
}
