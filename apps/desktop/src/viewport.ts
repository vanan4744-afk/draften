import { draftenApi } from './api';
import type {
  DisplayUnit,
  LayoutMode,
  LineType,
  PaperLayout,
  PaperSize,
  ProjectionAngle,
  RenderInfiniteGuide,
  RenderScene,
  SnapCandidate,
  SnapKind,
  ThemeTokens,
  ToolId,
  ViewPreset,
} from './types';
import { UNIT_MM_FACTOR, formatMm } from './types';

export interface DynamicHudState {
  visible: boolean;
  screenX: number;
  screenY: number;
  isRadial: boolean;
  primaryLabel: string;
  primaryDisplayVal: string;
  angleDegVal: string;
  anchorWorld: { x: number; y: number } | null;
  cursorWorld: { x: number; y: number };
}

export interface TrackingGuideInfo {
  kind: 'ortho' | 'polar' | 'align_h' | 'align_v';
  origin: { x: number; y: number };
  angleDeg: number;
  label: string;
}

export interface MeasureReadout {
  p1: { x: number; y: number };
  p2: { x: number; y: number };
  distanceMm: number;
  dxMm: number;
  dyMm: number;
  angleDeg: number;
}

export interface ViewportCallbacks {
  onCommitLine: (x1: number, y1: number, x2: number, y2: number) => void;
  onCommitCircle: (cx: number, cy: number, radiusMm: number) => void;
  onCommitEntity: (kind: Record<string, unknown>, label: string) => void;
  onModifyClick: (entityId: string | null, worldPoint: { x: number; y: number }) => void;
  onClickEntity: (entityId: string | null) => void;
  onCursorMove: (wx: number, wy: number, wz: number, snapLabel?: string) => void;
  onViewChange: (preset: ViewPreset) => void;
  onSelectionChange?: (ids: string[], mode: 'single' | 'window' | 'crossing') => void;
  onDynamicHudUpdate?: (hud: DynamicHudState | null) => void;
  onMeasureComplete?: (m: MeasureReadout) => void;
  onMatchPropClick?: (entityId: string | null) => void;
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

export const MIN_VIEWPORT_ZOOM = 0.001;
export const MAX_VIEWPORT_ZOOM = 10000;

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

const DRAW_TOOLS = new Set<ToolId>([
  'line',
  'polyline',
  'rect',
  'circle',
  'arc',
  'ellipse',
  'polygon',
  'spline',
  'xline',
  'ray',
  'measure',
]);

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

const SNAP_SHORT_LABELS: Record<SnapKind, string> = {
  endpoint: 'END',
  midpoint: 'MID',
  center: 'CEN',
  quadrant: 'QUAD',
  intersection: 'INT',
  perpendicular: 'PERP',
  tangent: 'TAN',
  nearest: 'NEAR',
};

/**
 * High-precision Drafting Viewport (`0.001x`–`10,000x` zoom-to-cursor, C0 continuous
 * cross-fade adaptive grid, smart snap glyphs + infinite alignment tracking guides,
 * XLine/Ray non-printing construction guides, Dynamic Input HUD hook, and 2-way
 * Window/Crossing box selection).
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
  private snapEnabled = false;
  private osnapEnabled = true;
  private orthoEnabled = false;
  private polarEnabled = true;
  private dynEnabled = true;
  private fullCrosshair = false;
  private smoothZoomDamping = true;
  private readonly snapStepMm = 10;
  private tool: ToolId = 'select';
  private selectedEntityId: string | null = null;
  private selectedEntityIds = new Set<string>();
  private hoveredEntityId: string | null = null;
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
  private targetZoom = 2.6;
  private zoomAnchorSx = 400;
  private zoomAnchorSy = 250;
  private zoomAnimRaf: number | null = null;
  private panX = 0;
  private panY = 0;

  // Interaction state
  private width = 800;
  private height = 500;
  private dpr = 1;
  private lastPointerX = 400;
  private lastPointerY = 250;
  private pointerInside = false;
  private isPanning = false;
  private boxSelectStart: { sx: number; sy: number } | null = null;
  private boxSelectCurrent: { sx: number; sy: number } | null = null;
  private anchorWorld: { x: number; y: number } | null = null;
  private acquiredSnapPt: { x: number; y: number } | null = null;
  private activeTracking: TrackingGuideInfo | null = null;
  private lastMeasure: MeasureReadout | null = null;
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
    if (this.zoomAnimRaf !== null) {
      cancelAnimationFrame(this.zoomAnimRaf);
      this.zoomAnimRaf = null;
    }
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
    this.emitDynamicHud();
    this.scheduleRender();
  }

  public setFullCrosshair(enabled: boolean): void {
    this.fullCrosshair = enabled;
    this.updateCursorStyle();
    this.scheduleRender();
  }

  public setDynEnabled(enabled: boolean): void {
    this.dynEnabled = enabled;
    this.emitDynamicHud();
    this.scheduleRender();
  }

  public isDynEnabled(): boolean {
    return this.dynEnabled;
  }

  public setSmoothDamping(enabled: boolean): void {
    this.smoothZoomDamping = enabled;
  }

  public getZoom(): number {
    return this.zoom;
  }

  public setZoom(newZoom: number, sx?: number, sy?: number): void {
    const clamped = Math.max(MIN_VIEWPORT_ZOOM, Math.min(MAX_VIEWPORT_ZOOM, newZoom));
    const ax = sx ?? this.width * 0.5;
    const ay = sy ?? this.height * 0.52;
    this.applyZoomAroundScreen(clamped, ax, ay);
    this.targetZoom = this.zoom;
    this.scheduleRender();
  }

  public getActiveTracking(): TrackingGuideInfo | null {
    return this.activeTracking;
  }

  public getSelectedEntities(): string[] {
    return Array.from(this.selectedEntityIds);
  }

  public setSelectedEntities(ids: string[]): void {
    this.selectedEntityIds = new Set(ids);
    this.selectedEntityId = ids[0] ?? null;
    this.scheduleRender();
  }

  public cancelActiveOperation(): void {
    this.anchorWorld = null;
    this.arcRadiusPt = null;
    this.multiPoints = [];
    this.boxSelectStart = null;
    this.boxSelectCurrent = null;
    this.activeTracking = null;
    this.lastMeasure = null;
    this.emitDynamicHud();
    this.scheduleRender();
  }

  public setTool(tool: ToolId): void {
    this.tool = tool;
    this.anchorWorld = null;
    this.arcRadiusPt = null;
    this.multiPoints = [];
    this.boxSelectStart = null;
    this.boxSelectCurrent = null;
    this.activeTracking = null;
    if (tool !== 'measure') {
      this.lastMeasure = null;
    }
    this.updateCursorStyle();
    this.emitDynamicHud();
    this.scheduleRender();
  }

  private updateCursorStyle(): void {
    if (this.hoveredCubeFace) {
      this.canvas.style.cursor = 'pointer';
      return;
    }
    if (DRAW_TOOLS.has(this.tool) || this.fullCrosshair) {
      this.canvas.style.cursor = 'crosshair';
    } else if (this.tool === 'delete') {
      this.canvas.style.cursor = 'not-allowed';
    } else if (MODIFY_TOOLS.has(this.tool) || this.tool === 'match_prop') {
      this.canvas.style.cursor = 'cell';
    } else {
      this.canvas.style.cursor = 'default';
    }
  }

  /**
   * Commit geometry directly from Dynamic Input (`Length/Radius` in current display unit + `Angle` in degrees).
   */
  public commitDynamicPolar(primaryInDisplayUnit: number, angleDeg: number): boolean {
    if (!DRAW_TOOLS.has(this.tool)) return false;
    const valMm = primaryInDisplayUnit * UNIT_MM_FACTOR[this.displayUnit];
    if (!Number.isFinite(valMm) || !Number.isFinite(angleDeg)) return false;
    const angRad = (angleDeg * Math.PI) / 180;

    // If no anchor yet, treat (primary, angle) as (X, Y) coordinates or start at (0,0) if radial
    if (!this.anchorWorld) {
      this.anchorWorld = { x: valMm * Math.cos(angRad), y: valMm * Math.sin(angRad) };
      this.hoverWorld = { ...this.anchorWorld };
      if (this.tool === 'polyline' || this.tool === 'spline') {
        this.multiPoints.push({ ...this.anchorWorld });
      }
      this.emitDynamicHud();
      this.scheduleRender();
      return true;
    }

    const a = this.anchorWorld;
    if (valMm <= 1e-6) return false;
    const target = {
      x: a.x + valMm * Math.cos(angRad),
      y: a.y + valMm * Math.sin(angRad),
    };
    this.commitSecondPoint(a, target);
    return true;
  }

  private commitSecondPoint(a: { x: number; y: number }, world: { x: number; y: number }): void {
    const dist = Math.hypot(world.x - a.x, world.y - a.y);
    if (this.tool === 'polyline' || this.tool === 'spline') {
      if (dist > 1e-4) {
        this.multiPoints.push(world);
        this.anchorWorld = world;
        this.hoverWorld = world;
      }
      this.emitDynamicHud();
      this.scheduleRender();
      return;
    }

    if (this.tool === 'line') {
      if (dist > 1e-4) {
        this.callbacks.onCommitLine(a.x, a.y, world.x, world.y);
      }
    } else if (this.tool === 'rect') {
      const dx = Math.abs(world.x - a.x);
      const dy = Math.abs(world.y - a.y);
      if (dx > 1e-4 && dy > 1e-4) {
        const pts = [
          { x: a.x, y: a.y },
          { x: world.x, y: a.y },
          { x: world.x, y: world.y },
          { x: a.x, y: world.y },
        ];
        this.callbacks.onCommitEntity(
          { type: 'polyline2_d', points: pts, closed: true },
          `Persegi ${dx.toFixed(1)}×${dy.toFixed(1)}`,
        );
      }
    } else if (this.tool === 'circle') {
      if (dist > 1e-4) {
        this.callbacks.onCommitCircle(a.x, a.y, dist);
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
      if (dist > 1e-4) {
        this.callbacks.onCommitEntity(
          { type: 'polygon2_d', center: a, radius_mm: dist, sides: 6, rotation_rad: 0 },
          `Polygon (6) R=${dist.toFixed(1)}`,
        );
      }
    } else if (this.tool === 'xline') {
      if (dist > 1e-4) {
        this.callbacks.onCommitEntity(
          {
            type: 'xline2_d',
            origin: a,
            direction: { x: (world.x - a.x) / dist, y: (world.y - a.y) / dist },
          },
          'XLine (Konstruksi)',
        );
      }
    } else if (this.tool === 'ray') {
      if (dist > 1e-4) {
        this.callbacks.onCommitEntity(
          {
            type: 'ray2_d',
            origin: a,
            direction: { x: (world.x - a.x) / dist, y: (world.y - a.y) / dist },
          },
          'Ray (Konstruksi)',
        );
      }
    } else if (this.tool === 'measure') {
      const dxMm = world.x - a.x;
      const dyMm = world.y - a.y;
      const angleDeg = (Math.atan2(dyMm, dxMm) * 180) / Math.PI;
      const m: MeasureReadout = {
        p1: a,
        p2: world,
        distanceMm: dist,
        dxMm,
        dyMm,
        angleDeg,
      };
      this.lastMeasure = m;
      this.callbacks.onMeasureComplete?.(m);
    }

    this.anchorWorld = null;
    this.activeTracking = null;
    this.emitDynamicHud();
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
      this.emitDynamicHud();
      this.scheduleRender();
    } else if (this.tool === 'spline' && this.multiPoints.length >= 2) {
      const pts = this.multiPoints.slice();
      this.multiPoints = [];
      this.anchorWorld = null;
      this.callbacks.onCommitEntity(
        { type: 'spline2_d', control_points: pts, closed: false },
        `Spline (${pts.length} pts)`,
      );
      this.emitDynamicHud();
      this.scheduleRender();
    }
  }

  public setOsnapEnabled(enabled: boolean): void {
    this.osnapEnabled = enabled;
    if (!enabled) {
      this.activeSnap = null;
      this.acquiredSnapPt = null;
    }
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

  public isShowGrid(): boolean {
    return this.showGrid;
  }

  public setSnapEnabled(snap: boolean): void {
    this.snapEnabled = snap;
    this.scheduleRender();
  }

  public setSelectedEntity(id: string | null): void {
    this.selectedEntityId = id;
    this.selectedEntityIds.clear();
    if (id) this.selectedEntityIds.add(id);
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
    this.targetZoom = 2.6;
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

  private applyZoomAroundScreen(nextZoom: number, sx: number, sy: number): void {
    const clamped = Math.max(MIN_VIEWPORT_ZOOM, Math.min(MAX_VIEWPORT_ZOOM, nextZoom));
    const mx = sx - this.width * 0.5 - this.panX;
    const my = sy - this.height * 0.52 - this.panY;
    const prevZoom = this.zoom;
    this.zoom = clamped;
    const ratio = this.zoom / prevZoom;
    this.panX -= mx * (ratio - 1);
    this.panY -= my * (ratio - 1);
  }

  private startZoomDampingLoop(): void {
    if (this.zoomAnimRaf !== null) return;
    const tick = () => {
      const ratio = this.targetZoom / Math.max(1e-9, this.zoom);
      if (Math.abs(ratio - 1) < 0.002) {
        this.applyZoomAroundScreen(this.targetZoom, this.zoomAnchorSx, this.zoomAnchorSy);
        this.zoomAnimRaf = null;
        this.render();
        return;
      }
      const stepZoom = this.zoom * Math.pow(ratio, 0.42);
      this.applyZoomAroundScreen(stepZoom, this.zoomAnchorSx, this.zoomAnchorSy);
      this.render();
      this.zoomAnimRaf = requestAnimationFrame(tick);
    };
    this.zoomAnimRaf = requestAnimationFrame(tick);
  }

  private project(wx: number, wy: number, wz: number): [number, number] {
    const b = getBasis(this.viewPreset);
    const p: Vec3 = { x: wx, y: wy, z: wz };
    const sx = this.width * 0.5 + this.panX + dot(p, b.right) * this.zoom;
    const sy = this.height * 0.52 + this.panY - dot(p, b.up) * this.zoom;
    return [sx, sy];
  }

  /** Intersect screen ray with working plane (Z=0 for iso/top, Y=0 for front, X=0 for right). */
  private unprojectToPlane(sx: number, sy: number, allowGridSnap = true): { x: number; y: number } {
    const b = getBasis(this.viewPreset);
    const safeZoom = Math.max(MIN_VIEWPORT_ZOOM * 0.5, this.zoom);
    const u = (sx - (this.width * 0.5 + this.panX)) / safeZoom;
    const v = -(sy - (this.height * 0.52 + this.panY)) / safeZoom;

    let x = 0;
    let y = 0;
    if (this.viewPreset === 'iso') {
      const det = b.right.x * b.up.y - b.right.y * b.up.x;
      if (Math.abs(det) > 1e-9) {
        x = (u * b.up.y - b.right.y * v) / det;
        y = (b.right.x * v - u * b.up.x) / det;
      }
    } else {
      x = u;
      y = v;
    }

    if (allowGridSnap && this.snapEnabled) {
      const { fineStep } = this.computeCrossFadeGridLevels();
      const step = Math.max(1e-4, fineStep > 0 ? fineStep : this.snapStepMm);
      x = Math.round(x / step) * step;
      y = Math.round(y / step) * step;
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

    // 2. C0-continuous cross-fade adaptive grid (0.001x - 10,000x)
    if (this.showGrid) {
      this.drawCrossFadeGrid(ctx);
    }

    // 3. Subtle origin axes on the drafting plane
    this.drawPlaneAxes(ctx);

    // 4. Infinite non-printing construction guides (XLine / Ray)
    this.drawConstructionGuides(ctx);

    // 5. Rust-extracted origin-relative geometry (`RenderScene`)
    this.drawSceneGeometry(ctx, false);
    this.drawSceneTexts(ctx, false);

    // 6. Smart alignment tracking dashed guides + rubber-band preview + measure readout
    this.drawTrackingGuides(ctx);
    this.drawActivePreview(ctx);
    this.drawMeasureOverlay(ctx);

    // 7. Two-way Window (blue solid) / Crossing (green dashed) selection box
    this.drawBoxSelection(ctx);

    // 8. Full-canvas CAD crosshair (in 2D drafting profiles)
    if (this.fullCrosshair && this.pointerInside && !this.hoveredCubeFace) {
      this.drawFullCrosshair(ctx);
    }

    // 9. Top-right clickable ViewCube
    this.drawViewCube(ctx);

    // 10. Bottom-left Z-up Coordinate Triad
    this.drawTriad(ctx);
  }

  private drawFullCrosshair(ctx: CanvasRenderingContext2D): void {
    const dark = this.isDark(this.tokens.canvas);
    const sx = this.snapCrisp(this.lastPointerX);
    const sy = this.snapCrisp(this.lastPointerY);
    ctx.save();
    ctx.strokeStyle = dark ? 'rgba(226, 232, 240, 0.34)' : 'rgba(30, 41, 59, 0.28)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, sy);
    ctx.lineTo(this.width, sy);
    ctx.moveTo(sx, 0);
    ctx.lineTo(sx, this.height);
    ctx.stroke();
    // Pickbox at center
    ctx.strokeStyle = dark ? 'rgba(226, 232, 240, 0.65)' : 'rgba(30, 41, 59, 0.55)';
    ctx.strokeRect(sx - 4, sy - 4, 8, 8);
    ctx.restore();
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

    ctx.save();
    ctx.beginPath();
    ctx.rect(bx + 1, by + 1, bw - 2, bh - 2);
    ctx.clip();

    const denom = Math.max(0.01, this.paperLayout.scale_denom || 1);
    const paperZoom = fitScale / denom;
    const vpCx = bx + bw * 0.46;
    const vpCy = by + bh * 0.48;
    const center = this.paperLayout.viewport_center_mm;

    // Note: scene.guides (Xline2D / Ray2D) are intentionally NOT drawn in Paper Layout (non-printing).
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

  /**
   * Continuous power-of-10 decade ladder (`fineStep`, `majorStep = 10*fineStep`, `superStep = 100*fineStep`)
   * with continuous blend factor `fade = 1 - frac` in `[0, 1]` so sub-grids cross-fade with zero flicker.
   */
  private computeCrossFadeGridLevels(): {
    fineStep: number;
    majorStep: number;
    superStep: number;
    subFade: number;
  } {
    const safeZoom = Math.max(MIN_VIEWPORT_ZOOM * 0.5, this.zoom);
    // At frac=0 -> fineStep is 110px wide; as zoom shrinks 10x, frac->1 -> fineStep shrinks to 11px with alpha->0
    const logVal = Math.log10(110 / safeZoom);
    const k = Math.floor(logVal);
    const frac = logVal - k;
    const fineStep = Math.pow(10, k);
    return {
      fineStep,
      majorStep: fineStep * 10,
      superStep: fineStep * 100,
      subFade: Math.max(0, Math.min(1, 1 - frac)),
    };
  }

  private getVisiblePlaneBounds(step: number): {
    minX: number;
    maxX: number;
    minY: number;
    maxY: number;
  } {
    const corners = [
      this.unprojectToPlane(0, 0, false),
      this.unprojectToPlane(this.width, 0, false),
      this.unprojectToPlane(0, this.height, false),
      this.unprojectToPlane(this.width, this.height, false),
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
    const maxCells = 140;
    const cx = (minX + maxX) * 0.5;
    const cy = (minY + maxY) * 0.5;
    const halfSpan = step * maxCells;
    return {
      minX: Math.max(minX - step, cx - halfSpan),
      maxX: Math.min(maxX + step, cx + halfSpan),
      minY: Math.max(minY - step, cy - halfSpan),
      maxY: Math.min(maxY + step, cy + halfSpan),
    };
  }

  private snapCrisp(v: number): number {
    return Math.round(v) + 0.5;
  }

  private drawCrossFadeGrid(ctx: CanvasRenderingContext2D): void {
    const { fineStep, majorStep, subFade } = this.computeCrossFadeGridLevels();
    const isIso = this.viewPreset === 'iso';
    const ortho = !isIso;
    const dark = this.isDark(this.tokens.canvas);

    let minX: number;
    let maxX: number;
    let minY: number;
    let maxY: number;
    if (isIso) {
      const center = this.unprojectToPlane(this.width * 0.5, this.height * 0.52, false);
      const isoExtent = majorStep * 6;
      minX = Math.floor((center.x - isoExtent) / fineStep) * fineStep;
      maxX = Math.ceil((center.x + isoExtent) / fineStep) * fineStep;
      minY = Math.floor((center.y - isoExtent) / fineStep) * fineStep;
      maxY = Math.ceil((center.y + isoExtent) / fineStep) * fineStep;
    } else {
      const bounds = this.getVisiblePlaneBounds(fineStep);
      minX = Math.floor(bounds.minX / fineStep) * fineStep;
      maxX = Math.ceil(bounds.maxX / fineStep) * fineStep;
      minY = Math.floor(bounds.minY / fineStep) * fineStep;
      maxY = Math.ceil(bounds.maxY / fineStep) * fineStep;
    }

    ctx.save();
    const drawTier = (step: number, skipMultiple: number, color: string, alpha: number, lw: number) => {
      if (alpha <= 0.015) return;
      ctx.beginPath();
      ctx.strokeStyle = color;
      ctx.globalAlpha = alpha;
      ctx.lineWidth = lw;

      const startX = Math.floor(minX / step) * step;
      const startY = Math.floor(minY / step) * step;
      let guard = 0;

      for (let x = startX; x <= maxX + step * 0.1 && guard < 400; x += step, guard++) {
        const idx = Math.round(x / step);
        if (idx === 0) continue;
        if (skipMultiple > 0 && idx % skipMultiple === 0) continue;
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

      guard = 0;
      for (let y = startY; y <= maxY + step * 0.1 && guard < 400; y += step, guard++) {
        const idy = Math.round(y / step);
        if (idy === 0) continue;
        if (skipMultiple > 0 && idy % skipMultiple === 0) continue;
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

    const baseMinorAlpha = dark ? 0.56 : 0.72;
    const baseMajorAlpha = dark ? 0.88 : 0.94;
    // Sub-grid smoothly fades with smoothstep(subFade)
    const smoothSub = subFade * subFade * (3 - 2 * subFade);
    drawTier(fineStep, 10, this.tokens.gridMinor, baseMinorAlpha * smoothSub, 0.7);
    // Intermediate decade smoothly morphs from minor intensity toward major intensity
    const midAlpha = baseMinorAlpha + (baseMajorAlpha - baseMinorAlpha) * (1 - smoothSub * 0.45);
    drawTier(majorStep, 10, this.tokens.gridMajor, midAlpha, 0.9);
    // Super-major anchor lines remain rock-steady
    drawTier(majorStep * 10, 0, this.tokens.gridMajor, baseMajorAlpha, 1.05);

    if (isIso) {
      const cx = this.width * 0.5;
      const cy = this.height * 0.52;
      const outer = Math.max(this.width, this.height) * 0.64;
      const inner = outer * 0.4;
      const fade = ctx.createRadialGradient(cx, cy, inner, cx, cy, outer);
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
    const { majorStep } = this.computeCrossFadeGridLevels();
    const isIso = this.viewPreset === 'iso';
    const ortho = !isIso;
    const span = isIso
      ? majorStep * 8
      : (Math.max(this.width, this.height) * 2) / Math.max(MIN_VIEWPORT_ZOOM * 0.5, this.zoom);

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
    const dark = this.isDark(this.tokens.canvas);
    const axisAlpha = dark ? 0.68 : 0.62;
    drawAxis(-span, 0, 0, span, 0, 0, this.tokens.axisX, axisAlpha);
    if (this.viewPreset !== 'front') {
      drawAxis(0, -span, 0, 0, span, 0, this.tokens.axisY, axisAlpha);
    }
    if (this.viewPreset === 'iso' || this.viewPreset === 'front' || this.viewPreset === 'right') {
      const zSpan = this.viewPreset === 'iso' ? majorStep * 4 : span;
      drawAxis(0, 0, -zSpan * (isIso ? 0.25 : 1), 0, 0, zSpan, this.tokens.axisZ, axisAlpha * (isIso ? 0.9 : 1));
    }

    const [ox, oy] = this.project(0, 0, 0);
    if (ox >= -20 && ox <= this.width + 20 && oy >= -20 && oy <= this.height + 20) {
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
    }
    ctx.restore();
  }

  /**
   * Draw infinite `Xline2D` and semi-infinite `Ray2D` construction lines clipped across the entire viewport.
   */
  private drawConstructionGuides(ctx: CanvasRenderingContext2D): void {
    const guides = this.scene?.guides;
    if (!guides || guides.length === 0) return;
    const dark = this.isDark(this.tokens.canvas);
    const diagSpan = Math.hypot(this.width, this.height) * 2.2;

    ctx.save();
    for (const g of guides) {
      const isSelected = this.selectedEntityIds.has(g.entity_id) || g.entity_id === this.selectedEntityId;
      const isHover = g.entity_id === this.hoveredEntityId;
      const [ox, oy] = this.project(g.origin_gpu[0], g.origin_gpu[1], g.origin_gpu[2]);
      const [tx, ty] = this.project(
        g.origin_gpu[0] + g.dir_gpu[0],
        g.origin_gpu[1] + g.dir_gpu[1],
        g.origin_gpu[2] + g.dir_gpu[2],
      );
      const sdx = tx - ox;
      const sdy = ty - oy;
      const slen = Math.hypot(sdx, sdy);
      if (slen < 1e-6) continue;
      const ux = sdx / slen;
      const uy = sdy / slen;

      const x1 = g.bidirectional ? ox - ux * diagSpan : ox;
      const y1 = g.bidirectional ? oy - uy * diagSpan : oy;
      const x2 = ox + ux * diagSpan;
      const y2 = oy + uy * diagSpan;

      ctx.beginPath();
      ctx.setLineDash([9, 4, 2, 4]);
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.strokeStyle = isSelected
        ? this.tokens.highlight
        : isHover
          ? '#38BDF8'
          : dark
            ? 'rgba(96, 165, 250, 0.62)'
            : 'rgba(37, 99, 235, 0.56)';
      ctx.lineWidth = isSelected ? 2.1 : 1.15;
      ctx.stroke();

      // Small origin anchor ring for Ray/XLine
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.arc(ox, oy, 3.2, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.restore();
  }

  private drawSceneGeometry(ctx: CanvasRenderingContext2D, forceLight: boolean): void {
    if (!this.scene) return;
    const isCanvasDark = forceLight ? false : this.isDark(this.tokens.canvas);

    ctx.save();
    for (const seg of this.scene.segments) {
      const isSelected =
        this.selectedEntityIds.has(seg.entity_id) || seg.entity_id === this.selectedEntityId;
      const isSecondary = seg.entity_id === this.secondaryEntityId;
      const isHovered = seg.entity_id === this.hoveredEntityId;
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
      } else if (isHovered) {
        ctx.strokeStyle = isCanvasDark ? '#60A5FA' : '#2563EB';
        ctx.lineWidth = Math.max(2.0, seg.lineweight_mm * 5.2);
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

  /**
   * Draw infinite dashed alignment tracking guide (`0°/15°/30°/45°/90°` polar, ortho, or snap alignment).
   */
  private drawTrackingGuides(ctx: CanvasRenderingContext2D): void {
    const tr = this.activeTracking;
    if (!tr) return;
    const [ox, oy] = this.project(tr.origin.x, tr.origin.y, 0);
    const rad = (tr.angleDeg * Math.PI) / 180;
    const [tx, ty] = this.project(tr.origin.x + Math.cos(rad) * 10, tr.origin.y + Math.sin(rad) * 10, 0);
    const dx = tx - ox;
    const dy = ty - oy;
    const len = Math.hypot(dx, dy);
    if (len < 1e-6) return;
    const ux = dx / len;
    const uy = dy / len;
    const span = Math.hypot(this.width, this.height) * 2;

    ctx.save();
    ctx.beginPath();
    ctx.setLineDash([5, 5]);
    ctx.strokeStyle = '#16A34A';
    ctx.globalAlpha = 0.78;
    ctx.lineWidth = 1.15;
    ctx.moveTo(ox - ux * span, oy - uy * span);
    ctx.lineTo(ox + ux * span, oy + uy * span);
    ctx.stroke();

    // Small anchor cross on acquired alignment point
    if (tr.kind === 'align_h' || tr.kind === 'align_v') {
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.moveTo(ox - 4, oy);
      ctx.lineTo(ox + 4, oy);
      ctx.moveTo(ox, oy - 4);
      ctx.lineTo(ox, oy + 4);
      ctx.stroke();
    }
    ctx.restore();
  }

  /**
   * Distinct sharp OSNAP glyph + short label (`END`, `MID`, `CEN`, `INT`, `PERP`, `TAN`, `QUAD`).
   */
  private drawOsnapMarker(ctx: CanvasRenderingContext2D): void {
    if (!this.osnapEnabled || !this.activeSnap) return;
    const origin = this.scene?.origin_offset_mm ?? { x: 0, y: 0, z: 0 };
    const [sx, sy] = this.project(
      this.activeSnap.point.x - origin.x,
      this.activeSnap.point.y - origin.y,
      0,
    );
    ctx.save();
    ctx.strokeStyle = '#16A34A';
    ctx.fillStyle = '#16A34A';
    ctx.lineWidth = 1.85;

    const r = 6.5;
    switch (this.activeSnap.kind) {
      case 'endpoint':
        // Square
        ctx.strokeRect(sx - r, sy - r, r * 2, r * 2);
        break;
      case 'midpoint':
        // Triangle
        ctx.beginPath();
        ctx.moveTo(sx, sy - r - 1);
        ctx.lineTo(sx + r + 1, sy + r);
        ctx.lineTo(sx - r - 1, sy + r);
        ctx.closePath();
        ctx.stroke();
        break;
      case 'center':
        // Circle + center dot
        ctx.beginPath();
        ctx.arc(sx, sy, r, 0, Math.PI * 2);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(sx, sy, 1.6, 0, Math.PI * 2);
        ctx.fill();
        break;
      case 'quadrant':
        // Diamond
        ctx.beginPath();
        ctx.moveTo(sx, sy - r - 1);
        ctx.lineTo(sx + r + 1, sy);
        ctx.lineTo(sx, sy + r + 1);
        ctx.lineTo(sx - r - 1, sy);
        ctx.closePath();
        ctx.stroke();
        break;
      case 'intersection':
        // Crisp X cross
        ctx.beginPath();
        ctx.moveTo(sx - r, sy - r);
        ctx.lineTo(sx + r, sy + r);
        ctx.moveTo(sx + r, sy - r);
        ctx.lineTo(sx - r, sy + r);
        ctx.stroke();
        break;
      case 'perpendicular':
        // Right-angle symbol (∟)
        ctx.beginPath();
        ctx.moveTo(sx - r, sy - r);
        ctx.lineTo(sx - r, sy + r);
        ctx.lineTo(sx + r, sy + r);
        ctx.moveTo(sx - r, sy + 1);
        ctx.lineTo(sx - 1, sy + 1);
        ctx.lineTo(sx - 1, sy + r);
        ctx.stroke();
        break;
      case 'tangent':
        // Circle with tangent line across top
        ctx.beginPath();
        ctx.arc(sx, sy + 1.5, r - 1.5, 0, Math.PI * 2);
        ctx.moveTo(sx - r - 1, sy - r + 2.5);
        ctx.lineTo(sx + r + 1, sy - r + 2.5);
        ctx.stroke();
        break;
      default:
        ctx.beginPath();
        ctx.arc(sx, sy, 4, 0, Math.PI * 2);
        ctx.stroke();
    }

    const shortLbl = SNAP_SHORT_LABELS[this.activeSnap.kind] ?? this.activeSnap.kind.toUpperCase();
    ctx.font = '700 9.5px ui-monospace, SFMono-Regular, monospace';
    const tw = ctx.measureText(shortLbl).width;
    ctx.fillStyle = 'rgba(22, 163, 74, 0.92)';
    ctx.beginPath();
    ctx.roundRect(sx + 9, sy - 20, tw + 8, 14, 3);
    ctx.fill();
    ctx.fillStyle = '#FFFFFF';
    ctx.textBaseline = 'middle';
    ctx.fillText(shortLbl, sx + 13, sy - 13);
    ctx.restore();
  }

  private applyConstraints(raw: { x: number; y: number }): { x: number; y: number } {
    this.activeTracking = null;
    const origin = this.scene?.origin_offset_mm ?? { x: 0, y: 0, z: 0 };

    if (this.osnapEnabled && this.activeSnap) {
      const snappedLocal = {
        x: this.activeSnap.point.x - origin.x,
        y: this.activeSnap.point.y - origin.y,
      };
      this.acquiredSnapPt = snappedLocal;
      return snappedLocal;
    }

    const tolMm = 9 / Math.max(MIN_VIEWPORT_ZOOM * 0.5, this.zoom);

    if (this.anchorWorld) {
      const a = this.anchorWorld;
      if (this.orthoEnabled) {
        const dx = Math.abs(raw.x - a.x);
        const dy = Math.abs(raw.y - a.y);
        if (dx >= dy) {
          const deg = raw.x >= a.x ? 0 : 180;
          this.activeTracking = { kind: 'ortho', origin: a, angleDeg: deg, label: `Ortho ${deg}°` };
          return { x: raw.x, y: a.y };
        }
        const deg = raw.y >= a.y ? 90 : -90;
        this.activeTracking = { kind: 'ortho', origin: a, angleDeg: deg, label: `Ortho ${deg}°` };
        return { x: a.x, y: raw.y };
      }

      if (this.polarEnabled) {
        const dx = raw.x - a.x;
        const dy = raw.y - a.y;
        const len = Math.hypot(dx, dy);
        if (len > 1e-4) {
          // 15° polar increments (covers 0°, 15°, 30°, 45°, 60°, 75°, 90°, ...)
          const step = Math.PI / 12;
          const ang = Math.atan2(dy, dx);
          const snapped = Math.round(ang / step) * step;
          if (Math.abs(ang - snapped) < 0.085) {
            const deg = Math.round((snapped * 180) / Math.PI);
            this.activeTracking = {
              kind: 'polar',
              origin: a,
              angleDeg: deg,
              label: `Polar ${deg}°`,
            };
            return {
              x: a.x + len * Math.cos(snapped),
              y: a.y + len * Math.sin(snapped),
            };
          }
        }
      }
    }

    // Horizontal / vertical alignment tracking against acquired snap point or world origin
    if (this.polarEnabled && (DRAW_TOOLS.has(this.tool) || MODIFY_TOOLS.has(this.tool))) {
      const refPt = this.acquiredSnapPt ?? { x: 0, y: 0 };
      if (Math.abs(raw.y - refPt.y) <= tolMm) {
        this.activeTracking = {
          kind: 'align_h',
          origin: refPt,
          angleDeg: 0,
          label: 'Track H 0°',
        };
        return { x: raw.x, y: refPt.y };
      }
      if (Math.abs(raw.x - refPt.x) <= tolMm) {
        this.activeTracking = {
          kind: 'align_v',
          origin: refPt,
          angleDeg: 90,
          label: 'Track V 90°',
        };
        return { x: refPt.x, y: raw.y };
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
    const [ax, ay] = this.project(a.x, a.y, 0);
    const [bx, by] = this.project(b.x, b.y, 0);

    if (this.tool === 'line' || this.tool === 'polyline' || this.tool === 'spline' || this.tool === 'measure') {
      ctx.beginPath();
      if (this.multiPoints.length > 0 && (this.tool === 'polyline' || this.tool === 'spline')) {
        this.multiPoints.forEach((pt, idx) => {
          const [px, py] = this.project(pt.x, pt.y, 0);
          if (idx === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        });
        ctx.lineTo(bx, by);
      } else {
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
      }
      ctx.stroke();
      const len = Math.hypot(b.x - a.x, b.y - a.y);
      const ang = ((Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI).toFixed(1);
      labelText = `${formatMm(len, this.displayUnit, 2)} ∠ ${ang}°`;
    } else if (this.tool === 'rect') {
      const corners = [
        this.project(a.x, a.y, 0),
        this.project(b.x, a.y, 0),
        this.project(b.x, b.y, 0),
        this.project(a.x, b.y, 0),
      ];
      ctx.beginPath();
      corners.forEach(([px, py], i) => (i === 0 ? ctx.moveTo(px, py) : ctx.lineTo(px, py)));
      ctx.closePath();
      ctx.stroke();
      labelText = `${formatMm(Math.abs(b.x - a.x), this.displayUnit, 1)} × ${formatMm(Math.abs(b.y - a.y), this.displayUnit, 1)}`;
    } else if (this.tool === 'xline' || this.tool === 'ray') {
      const sdx = bx - ax;
      const sdy = by - ay;
      const slen = Math.hypot(sdx, sdy);
      if (slen > 1e-3) {
        const ux = sdx / slen;
        const uy = sdy / slen;
        const span = Math.hypot(this.width, this.height) * 2;
        ctx.beginPath();
        ctx.setLineDash([9, 4, 2, 4]);
        ctx.moveTo(this.tool === 'xline' ? ax - ux * span : ax, this.tool === 'xline' ? ay - uy * span : ay);
        ctx.lineTo(ax + ux * span, ay + uy * span);
        ctx.stroke();
      }
      const ang = ((Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI).toFixed(1);
      labelText = `${this.tool === 'xline' ? 'XLine' : 'Ray'} ∠ ${ang}°`;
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
      const rx = Math.max(1e-3, Math.abs(b.x - a.x));
      const ry = Math.max(1e-3, Math.abs(b.y - a.y));
      ctx.beginPath();
      for (let i = 0; i <= 48; i++) {
        const ang = (i * Math.PI * 2) / 48;
        const [px, py] = this.project(a.x + Math.cos(ang) * rx, a.y + Math.sin(ang) * ry, 0);
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.stroke();
      labelText = `${rx.toFixed(1)} × ${ry.toFixed(1)}`;
    } else if (this.tool === 'arc') {
      if (!this.arcRadiusPt) {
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

    if (labelText && !this.dynEnabled) {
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

  private drawMeasureOverlay(ctx: CanvasRenderingContext2D): void {
    const m = this.lastMeasure;
    if (!m) return;
    const [x1, y1] = this.project(m.p1.x, m.p1.y, 0);
    const [x2, y2] = this.project(m.p2.x, m.p2.y, 0);
    ctx.save();
    ctx.strokeStyle = '#7C3AED';
    ctx.lineWidth = 1.8;
    ctx.setLineDash([4, 3]);
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();
    ctx.setLineDash([]);
    const mx = (x1 + x2) * 0.5;
    const my = (y1 + y2) * 0.5 - 16;
    const txt = `ΔL=${formatMm(m.distanceMm, this.displayUnit, 2)} (ΔX=${formatMm(m.dxMm, this.displayUnit, 1)}, ΔY=${formatMm(m.dyMm, this.displayUnit, 1)}, ∠${m.angleDeg.toFixed(1)}°)`;
    ctx.font = '600 10.5px ui-monospace, SFMono-Regular, monospace';
    const w = ctx.measureText(txt).width + 14;
    ctx.fillStyle = 'rgba(124, 58, 237, 0.92)';
    ctx.beginPath();
    ctx.roundRect(mx - w * 0.5, my - 10, w, 20, 4);
    ctx.fill();
    ctx.fillStyle = '#FFFFFF';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(txt, mx, my);
    ctx.restore();
  }

  /**
   * Two-way CAD selection marquee:
   * - Left -> Right (`Window`): solid blue border + translucent blue fill
   * - Right -> Left (`Crossing`): dashed green border + translucent green fill
   */
  private drawBoxSelection(ctx: CanvasRenderingContext2D): void {
    if (!this.boxSelectStart || !this.boxSelectCurrent) return;
    const x0 = this.boxSelectStart.sx;
    const y0 = this.boxSelectStart.sy;
    const x1 = this.boxSelectCurrent.sx;
    const y1 = this.boxSelectCurrent.sy;
    if (Math.hypot(x1 - x0, y1 - y0) < 4) return;

    const isWindow = x1 >= x0;
    const rx = Math.min(x0, x1);
    const ry = Math.min(y0, y1);
    const rw = Math.abs(x1 - x0);
    const rh = Math.abs(y1 - y0);

    ctx.save();
    if (isWindow) {
      ctx.fillStyle = 'rgba(37, 99, 235, 0.14)';
      ctx.strokeStyle = '#2563EB';
      ctx.setLineDash([]);
    } else {
      ctx.fillStyle = 'rgba(22, 163, 74, 0.14)';
      ctx.strokeStyle = '#16A34A';
      ctx.setLineDash([6, 4]);
    }
    ctx.lineWidth = 1.4;
    ctx.fillRect(rx, ry, rw, rh);
    ctx.strokeRect(rx, ry, rw, rh);

    ctx.setLineDash([]);
    ctx.font = '700 9.5px ui-monospace, SFMono-Regular, monospace';
    ctx.fillStyle = isWindow ? '#2563EB' : '#16A34A';
    ctx.fillText(isWindow ? 'WINDOW' : 'CROSSING', rx + 5, Math.max(12, ry - 4));
    ctx.restore();
  }

  private computeEntitiesInScreenBox(
    x0: number,
    y0: number,
    x1: number,
    y1: number,
    isWindow: boolean,
  ): string[] {
    if (!this.scene) return [];
    const minX = Math.min(x0, x1);
    const maxX = Math.max(x0, x1);
    const minY = Math.min(y0, y1);
    const maxY = Math.max(y0, y1);

    const ptInside = (px: number, py: number): boolean =>
      px >= minX && px <= maxX && py >= minY && py <= maxY;

    // Liang-Barsky segment vs AABB intersection
    const segIntersectsRect = (ax: number, ay: number, bx: number, by: number): boolean => {
      if (ptInside(ax, ay) || ptInside(bx, by)) return true;
      const dx = bx - ax;
      const dy = by - ay;
      let t0 = 0;
      let t1 = 1;
      const clip = (p: number, q: number): boolean => {
        if (Math.abs(p) < 1e-9) return q >= 0;
        const r = q / p;
        if (p < 0) {
          if (r > t1) return false;
          if (r > t0) t0 = r;
        } else {
          if (r < t0) return false;
          if (r < t1) t1 = r;
        }
        return true;
      };
      return (
        clip(-dx, ax - minX) &&
        clip(dx, maxX - ax) &&
        clip(-dy, ay - minY) &&
        clip(dy, maxY - ay)
      );
    };

    const byEntity = new Map<string, { allInside: boolean; anyHit: boolean }>();
    const recordSeg = (id: string, ax: number, ay: number, bx: number, by: number) => {
      const st = byEntity.get(id) ?? { allInside: true, anyHit: false };
      const bothIn = ptInside(ax, ay) && ptInside(bx, by);
      if (!bothIn) st.allInside = false;
      if (bothIn || segIntersectsRect(ax, ay, bx, by)) st.anyHit = true;
      byEntity.set(id, st);
    };

    for (const seg of this.scene.segments) {
      const [ax, ay] = this.project(seg.start_gpu[0], seg.start_gpu[1], seg.start_gpu[2]);
      const [bx, by] = this.project(seg.end_gpu[0], seg.end_gpu[1], seg.end_gpu[2]);
      recordSeg(seg.entity_id, ax, ay, bx, by);
    }

    for (const txt of this.scene.texts ?? []) {
      const [tx, ty] = this.project(txt.position_gpu[0], txt.position_gpu[1], txt.position_gpu[2]);
      recordSeg(txt.entity_id, tx, ty, tx, ty);
    }

    // Infinite guides cannot be fully enclosed in a finite Window box, only Crossing-selected
    if (!isWindow) {
      const span = Math.hypot(this.width, this.height) * 2.2;
      for (const g of this.scene.guides ?? []) {
        const [ox, oy] = this.project(g.origin_gpu[0], g.origin_gpu[1], g.origin_gpu[2]);
        const [tx, ty] = this.project(
          g.origin_gpu[0] + g.dir_gpu[0],
          g.origin_gpu[1] + g.dir_gpu[1],
          g.origin_gpu[2] + g.dir_gpu[2],
        );
        const len = Math.hypot(tx - ox, ty - oy) || 1;
        const ux = (tx - ox) / len;
        const uy = (ty - oy) / len;
        const sx1 = g.bidirectional ? ox - ux * span : ox;
        const sy1 = g.bidirectional ? oy - uy * span : oy;
        const sx2 = ox + ux * span;
        const sy2 = oy + uy * span;
        if (segIntersectsRect(sx1, sy1, sx2, sy2)) {
          byEntity.set(g.entity_id, { allInside: false, anyHit: true });
        }
      }
    }

    const matched: string[] = [];
    for (const [id, st] of byEntity.entries()) {
      if (isWindow ? st.allInside && st.anyHit : st.anyHit) {
        matched.push(id);
      }
    }
    return matched;
  }

  private emitDynamicHud(): void {
    if (!this.callbacks.onDynamicHudUpdate) return;
    if (!this.dynEnabled || !DRAW_TOOLS.has(this.tool) || this.layoutMode === 'paper') {
      this.callbacks.onDynamicHudUpdate(null);
      return;
    }
    const factor = UNIT_MM_FACTOR[this.displayUnit];
    const isRadial = this.tool === 'circle' || this.tool === 'polygon' || this.tool === 'arc';
    const a = this.anchorWorld;
    const b = this.hoverWorld;

    if (!a) {
      this.callbacks.onDynamicHudUpdate({
        visible: this.pointerInside,
        screenX: this.lastPointerX,
        screenY: this.lastPointerY,
        isRadial: false,
        primaryLabel: 'X',
        primaryDisplayVal: (b.x / factor).toFixed(2),
        angleDegVal: (b.y / factor).toFixed(2),
        anchorWorld: null,
        cursorWorld: b,
      });
      return;
    }

    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const distMm = Math.hypot(dx, dy);
    const angDeg = (Math.atan2(dy, dx) * 180) / Math.PI;
    this.callbacks.onDynamicHudUpdate({
      visible: true,
      screenX: this.lastPointerX,
      screenY: this.lastPointerY,
      isRadial,
      primaryLabel: isRadial ? 'R' : 'L',
      primaryDisplayVal: (distMm / factor).toFixed(2),
      angleDegVal: angDeg.toFixed(1),
      anchorWorld: a,
      cursorWorld: b,
    });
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

    drawFace(topPts, 'top', 'TOP', dark ? '#3D4856' : '#E6ECF2', [0.866, 0.5, -0.866, 0.5]);
    drawFace(frontPts, 'front', 'FRONT', dark ? '#323C48' : '#CFD8E2', [0.82, 0.47, 0, 0.94]);
    drawFace(rightPts, 'right', 'RIGHT', dark ? '#2A333E' : '#BCC8D5', [0.82, -0.47, 0, 0.94]);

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

      const ang = Math.atan2(ey - oy, ex - ox);
      ctx.beginPath();
      ctx.moveTo(ex, ey);
      ctx.lineTo(ex - Math.cos(ang - 0.45) * 6, ey - Math.sin(ang - 0.45) * 6);
      ctx.lineTo(ex - Math.cos(ang + 0.45) * 6, ey - Math.sin(ang + 0.45) * 6);
      ctx.closePath();
      ctx.fillStyle = axis.color;
      ctx.fill();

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

  private hitGuideDistance(sx: number, sy: number, g: RenderInfiniteGuide): number {
    const [ox, oy] = this.project(g.origin_gpu[0], g.origin_gpu[1], g.origin_gpu[2]);
    const [tx, ty] = this.project(
      g.origin_gpu[0] + g.dir_gpu[0],
      g.origin_gpu[1] + g.dir_gpu[1],
      g.origin_gpu[2] + g.dir_gpu[2],
    );
    const dx = tx - ox;
    const dy = ty - oy;
    const lenSq = dx * dx + dy * dy;
    if (lenSq < 1e-6) return Infinity;
    let t = ((sx - ox) * dx + (sy - oy) * dy) / lenSq;
    if (!g.bidirectional && t < 0) t = 0;
    return Math.hypot(sx - (ox + t * dx), sy - (oy + t * dy));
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

    for (const g of this.scene.guides ?? []) {
      const d = this.hitGuideDistance(sx, sy, g);
      if (d < bestDist) {
        bestDist = d;
        bestId = g.entity_id;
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
    this.canvas.addEventListener('pointerenter', () => {
      this.pointerInside = true;
      this.scheduleRender();
    });
    this.canvas.addEventListener('pointerleave', () => {
      this.pointerInside = false;
      this.hoveredEntityId = null;
      this.emitDynamicHud();
      this.scheduleRender();
    });

    this.canvas.addEventListener('pointerdown', (e) => {
      this.canvas.setPointerCapture(e.pointerId);
      const rect = this.canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;
      this.lastPointerX = sx;
      this.lastPointerY = sy;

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

      // Middle/right click or Alt+click pans viewport smoothly in any tool
      if (e.button === 1 || e.button === 2 || e.altKey) {
        this.isPanning = true;
        this.canvas.style.cursor = 'grabbing';
        return;
      }

      const rawWorld = this.unprojectToPlane(sx, sy);
      const world = this.applyConstraints(rawWorld);

      if (DRAW_TOOLS.has(this.tool)) {
        if (this.tool === 'polyline' || this.tool === 'spline') {
          this.multiPoints.push(world);
          this.anchorWorld = world;
          this.hoverWorld = world;
          this.emitDynamicHud();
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
          this.emitDynamicHud();
          this.scheduleRender();
          return;
        }
        if (!this.anchorWorld) {
          this.anchorWorld = world;
          this.hoverWorld = world;
          this.lastMeasure = null;
          this.emitDynamicHud();
          this.scheduleRender();
        } else {
          this.commitSecondPoint(this.anchorWorld, world);
        }
        return;
      }

      if (this.tool === 'match_prop') {
        const hit = this.hitEntity(sx, sy);
        this.callbacks.onMatchPropClick?.(hit);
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
            if (e.shiftKey) {
              if (this.selectedEntityIds.has(hit)) this.selectedEntityIds.delete(hit);
              else this.selectedEntityIds.add(hit);
            } else {
              this.selectedEntityIds = new Set([hit]);
            }
            this.selectedEntityId = Array.from(this.selectedEntityIds)[0] ?? null;
            this.callbacks.onClickEntity(this.selectedEntityId);
            this.callbacks.onSelectionChange?.(Array.from(this.selectedEntityIds), 'single');
            this.scheduleRender();
          } else {
            // Start 2-way Window / Crossing box selection
            this.boxSelectStart = { sx, sy };
            this.boxSelectCurrent = { sx, sy };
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
      this.pointerInside = true;

      if (this.activePointers.has(e.pointerId)) {
        this.activePointers.set(e.pointerId, { x: sx, y: sy });
      }
      if (this.activePointers.size === 2) {
        const pts = Array.from(this.activePointers.values());
        const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
        if (this.lastPinchDist > 10) {
          const midX = (pts[0].x + pts[1].x) * 0.5;
          const midY = (pts[0].y + pts[1].y) * 0.5;
          this.applyZoomAroundScreen(this.zoom * (dist / this.lastPinchDist), midX, midY);
          this.targetZoom = this.zoom;
          this.scheduleRender();
        }
        this.lastPinchDist = dist;
        return;
      }

      const prevHoverCube = this.hoveredCubeFace;
      this.hoveredCubeFace = this.hitCube(sx, sy);
      if (prevHoverCube !== this.hoveredCubeFace) {
        this.updateCursorStyle();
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

      this.lastPointerX = sx;
      this.lastPointerY = sy;

      if (this.boxSelectStart) {
        this.boxSelectCurrent = { sx, sy };
        this.scheduleRender();
        return;
      }

      // Hover highlight in select/modify mode
      const nextHoverEnt = !DRAW_TOOLS.has(this.tool) ? this.hitEntity(sx, sy) : null;
      if (nextHoverEnt !== this.hoveredEntityId) {
        this.hoveredEntityId = nextHoverEnt;
        this.scheduleRender();
      }

      const rawWorld = this.unprojectToPlane(sx, sy);
      const origin = this.scene?.origin_offset_mm ?? { x: 0, y: 0, z: 0 };

      // Async Rust OSNAP lookup (including Perpendicular & Tangent relative to anchorWorld)
      if (this.osnapEnabled && (DRAW_TOOLS.has(this.tool) || MODIFY_TOOLS.has(this.tool)) && !this.snapQueryBusy) {
        this.snapQueryBusy = true;
        const radiusMm = Math.max(0.002, 13 / Math.max(MIN_VIEWPORT_ZOOM * 0.5, this.zoom));
        const worldAnchor = this.anchorWorld
          ? { x: origin.x + this.anchorWorld.x, y: origin.y + this.anchorWorld.y }
          : null;
        draftenApi
          .snapQuery({ x: origin.x + rawWorld.x, y: origin.y + rawWorld.y }, radiusMm, worldAnchor)
          .then((data) => {
            this.activeSnap = (data?.snap as SnapCandidate | null) ?? null;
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
        this.activeSnap?.kind ?? this.activeTracking?.label,
      );
      this.emitDynamicHud();
      if (DRAW_TOOLS.has(this.tool) || this.fullCrosshair || this.activeTracking) {
        this.scheduleRender();
      }
    });

    const endPointer = (e: PointerEvent) => {
      this.activePointers.delete(e.pointerId);
      if (this.activePointers.size < 2) this.lastPinchDist = 0;

      if (this.boxSelectStart && this.boxSelectCurrent) {
        const dx = this.boxSelectCurrent.sx - this.boxSelectStart.sx;
        const dy = this.boxSelectCurrent.sy - this.boxSelectStart.sy;
        if (Math.hypot(dx, dy) >= 4) {
          const isWindow = dx >= 0;
          const hits = this.computeEntitiesInScreenBox(
            this.boxSelectStart.sx,
            this.boxSelectStart.sy,
            this.boxSelectCurrent.sx,
            this.boxSelectCurrent.sy,
            isWindow,
          );
          if (e.shiftKey) {
            for (const id of hits) this.selectedEntityIds.add(id);
          } else {
            this.selectedEntityIds = new Set(hits);
          }
          this.selectedEntityId = Array.from(this.selectedEntityIds)[0] ?? null;
          this.callbacks.onClickEntity(this.selectedEntityId);
          this.callbacks.onSelectionChange?.(
            Array.from(this.selectedEntityIds),
            isWindow ? 'window' : 'crossing',
          );
        } else if (!e.shiftKey) {
          this.selectedEntityIds.clear();
          this.selectedEntityId = null;
          this.callbacks.onClickEntity(null);
          this.callbacks.onSelectionChange?.([], 'single');
        }
        this.boxSelectStart = null;
        this.boxSelectCurrent = null;
        this.scheduleRender();
      }

      if (this.isPanning) {
        this.isPanning = false;
        this.updateCursorStyle();
      }
    };
    this.canvas.addEventListener('pointerup', endPointer);
    this.canvas.addEventListener('pointercancel', endPointer);

    // Wide proportional zoom (0.001x - 10,000x) locked strictly to cursor
    this.canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const rect = this.canvas.getBoundingClientRect();
        const sx = e.clientX - rect.left;
        const sy = e.clientY - rect.top;
        const rawDy = e.deltaMode === 1 ? e.deltaY * 18 : e.deltaMode === 2 ? e.deltaY * 120 : e.deltaY;
        const clampedDy = Math.max(-360, Math.min(360, rawDy));
        const factor = Math.exp(-clampedDy * 0.0022);

        const base = this.zoomAnimRaf !== null ? this.targetZoom : this.zoom;
        const desired = Math.max(MIN_VIEWPORT_ZOOM, Math.min(MAX_VIEWPORT_ZOOM, base * factor));
        this.targetZoom = desired;
        this.zoomAnchorSx = sx;
        this.zoomAnchorSy = sy;

        if (this.smoothZoomDamping) {
          // Apply 68% immediately for zero-lag responsiveness, ease remaining 32% smoothly at 60fps
          const immediate = this.zoom * Math.pow(desired / Math.max(1e-9, this.zoom), 0.68);
          this.applyZoomAroundScreen(immediate, sx, sy);
          this.scheduleRender();
          this.startZoomDampingLoop();
        } else {
          this.applyZoomAroundScreen(desired, sx, sy);
          this.scheduleRender();
        }
      },
      { passive: false },
    );
  }
}
