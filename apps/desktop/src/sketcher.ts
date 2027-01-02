import type {
  ClosedLoop,
  SketchConstraint2D,
  SketchData,
  SketchPlane,
  SketchPointVar,
  SketchSolveReport,
  SolveStatus,
  ThemeTokens,
} from './types';

export type SketchToolId = 'select' | 'line' | 'rect' | 'circle' | 'arc';

export interface SketchEditorCallbacks {
  onSolveRequest: (sketch: SketchData) => Promise<SketchSolveReport | null>;
  onChange: () => void;
}

const STATUS_COLOR: Record<string, string> = {
  under_constrained: '#2563eb',
  fully_constrained: '#16a34a',
  over_constrained: '#d97706',
  conflicting: '#dc2626',
};

export function createStarterSketch(plane: SketchPlane = { plane_type: 'xy' }): SketchData {
  return {
    plane,
    points: [
      { id: 1, x: -30, y: -20, fixed: true },
      { id: 2, x: 30, y: -20, fixed: false },
      { id: 3, x: 30, y: 20, fixed: false },
      { id: 4, x: -30, y: 20, fixed: false },
    ],
    circles: [],
    entities: [
      { kind: 'line', id: 1, a: 1, b: 2 },
      { kind: 'line', id: 2, a: 2, b: 3 },
      { kind: 'line', id: 3, a: 3, b: 4 },
      { kind: 'line', id: 4, a: 4, b: 1 },
    ],
    constraints: [
      { kind: 'horizontal', id: 1, a: 1, b: 2 },
      { kind: 'distance', id: 2, a: 1, b: 2, length_mm: 60 },
      { kind: 'vertical', id: 3, a: 2, b: 3 },
      { kind: 'distance', id: 4, a: 2, b: 3, length_mm: 40 },
      { kind: 'horizontal', id: 5, a: 4, b: 3 },
      { kind: 'vertical', id: 6, a: 1, b: 4 },
    ],
    last_status: null,
    closed_loops: [],
  };
}

export function createEmptyPlaneSketch(plane: SketchPlane): SketchData {
  return {
    plane,
    points: [],
    circles: [],
    entities: [],
    constraints: [],
    last_status: null,
    closed_loops: [],
  };
}

export function statusColor(status: SolveStatus | null | undefined): string {
  if (!status) return STATUS_COLOR.under_constrained;
  return STATUS_COLOR[status.status] ?? STATUS_COLOR.under_constrained;
}

export class SketchEditor {
  readonly canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D | null;
  private theme: ThemeTokens;
  private callbacks: SketchEditorCallbacks;
  private width = 800;
  private height = 500;
  private scalePxPerMm = 4.2;
  private panX = 0;
  private panY = 0;

  sketch: SketchData = createStarterSketch();
  editingFeatureId: string | null = null;
  lastReport: SketchSolveReport | null = null;
  tool: SketchToolId = 'select';
  selectedPointIds: number[] = [];
  selectedEntityIds: number[] = [];

  private pendingPts: Array<{ x: number; y: number; existingId?: number }> = [];
  private cursorMm: { x: number; y: number } = { x: 0, y: 0 };
  private draggingPointId: number | null = null;

  constructor(canvas: HTMLCanvasElement, theme: ThemeTokens, callbacks: SketchEditorCallbacks) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.theme = theme;
    this.callbacks = callbacks;
    this.bindEvents();
  }

  setTheme(theme: ThemeTokens): void {
    this.theme = theme;
    this.render();
  }

  setTool(tool: SketchToolId): void {
    this.tool = tool;
    this.pendingPts = [];
    this.render();
  }

  setPlane(plane: SketchPlane): void {
    this.sketch.plane = plane;
    this.render();
    this.callbacks.onChange();
  }

  loadSketch(sketch: SketchData, featureId: string | null = null): void {
    this.sketch = structuredClone(sketch);
    this.editingFeatureId = featureId;
    this.selectedPointIds = [];
    this.selectedEntityIds = [];
    this.pendingPts = [];
    void this.solveNow();
  }

  resize(width: number, height: number, dpr = window.devicePixelRatio || 1): void {
    this.width = Math.max(100, width);
    this.height = Math.max(100, height);
    this.canvas.width = Math.round(this.width * dpr);
    this.canvas.height = Math.round(this.height * dpr);
    this.canvas.style.width = `${this.width}px`;
    this.canvas.style.height = `${this.height}px`;
    this.render();
  }

  async solveNow(): Promise<SketchSolveReport | null> {
    const report = await this.callbacks.onSolveRequest(this.sketch);
    if (report) {
      this.lastReport = report;
      this.sketch = report.sketch;
    }
    this.render();
    this.callbacks.onChange();
    return report;
  }

  private nextPointId(): number {
    return this.sketch.points.reduce((m, p) => Math.max(m, p.id), 0) + 1;
  }

  private nextCircleId(): number {
    return this.sketch.circles.reduce((m, c) => Math.max(m, c.id), 0) + 1;
  }

  private nextEntityId(): number {
    return this.sketch.entities.reduce((m, e) => Math.max(m, e.id), 0) + 1;
  }

  private nextConstraintId(): number {
    return this.sketch.constraints.reduce((m, c) => Math.max(m, c.id), 0) + 1;
  }

  private ensurePoint(x: number, y: number, existingId?: number): SketchPointVar {
    if (existingId !== undefined) {
      const hit = this.sketch.points.find((p) => p.id === existingId);
      if (hit) return hit;
    }
    const id = this.nextPointId();
    const p: SketchPointVar = { id, x: Math.round(x * 10) / 10, y: Math.round(y * 10) / 10, fixed: false };
    this.sketch.points.push(p);
    return p;
  }

  async addConstraintByKind(kind: SketchConstraint2D['kind'], valueMm?: number): Promise<string> {
    const lineEnts = this.sketch.entities.filter(
      (e): e is Extract<typeof e, { kind: 'line' }> =>
        e.kind === 'line' && (this.selectedEntityIds.length === 0 || this.selectedEntityIds.includes(e.id)),
    );
    const circleEnts = this.sketch.entities.filter(
      (e): e is Extract<typeof e, { kind: 'circle' | 'arc' }> =>
        (e.kind === 'circle' || e.kind === 'arc') &&
        (this.selectedEntityIds.length === 0 || this.selectedEntityIds.includes(e.id)),
    );
    const id = this.nextConstraintId();

    let added: SketchConstraint2D | null = null;
    if (kind === 'horizontal' && lineEnts[0]) {
      added = { kind: 'horizontal', id, a: lineEnts[0].a, b: lineEnts[0].b };
    } else if (kind === 'vertical' && lineEnts[0]) {
      added = { kind: 'vertical', id, a: lineEnts[0].a, b: lineEnts[0].b };
    } else if (kind === 'distance' && lineEnts[0]) {
      const pa = this.findPt(lineEnts[0].a);
      const pb = this.findPt(lineEnts[0].b);
      const curLen = pa && pb ? Math.hypot(pb.x - pa.x, pb.y - pa.y) : 50;
      added = {
        kind: 'distance',
        id,
        a: lineEnts[0].a,
        b: lineEnts[0].b,
        length_mm: valueMm ?? Math.round(curLen),
      };
    } else if (kind === 'radius' && circleEnts[0]) {
      added = {
        kind: 'radius',
        id,
        circle: circleEnts[0].circle_var,
        radius_mm: valueMm ?? Math.max(1, Math.round(circleEnts[0].radius_mm)),
      };
    } else if (kind === 'parallel' && lineEnts.length >= 2) {
      added = { kind: 'parallel', id, a1: lineEnts[0].a, a2: lineEnts[0].b, b1: lineEnts[1].a, b2: lineEnts[1].b };
    } else if (kind === 'perpendicular' && lineEnts.length >= 2) {
      added = { kind: 'perpendicular', id, a1: lineEnts[0].a, a2: lineEnts[0].b, b1: lineEnts[1].a, b2: lineEnts[1].b };
    } else if (kind === 'equal_length' && lineEnts.length >= 2) {
      added = { kind: 'equal_length', id, a1: lineEnts[0].a, a2: lineEnts[0].b, b1: lineEnts[1].a, b2: lineEnts[1].b };
    } else if (kind === 'tangent' && lineEnts[0] && circleEnts[0]) {
      added = { kind: 'tangent', id, line_a: lineEnts[0].a, line_b: lineEnts[0].b, circle: circleEnts[0].circle_var };
    } else if (kind === 'concentric' && circleEnts.length >= 2) {
      added = { kind: 'concentric', id, circle_a: circleEnts[0].circle_var, circle_b: circleEnts[1].circle_var };
    } else if (kind === 'angle' && lineEnts.length >= 2) {
      added = {
        kind: 'angle',
        id,
        a1: lineEnts[0].a,
        a2: lineEnts[0].b,
        b1: lineEnts[1].a,
        b2: lineEnts[1].b,
        angle_rad: ((valueMm ?? 45) * Math.PI) / 180,
      };
    } else if (kind === 'midpoint' && lineEnts[0]) {
      const midPt =
        this.selectedPointIds.find((pid) => pid !== lineEnts[0].a && pid !== lineEnts[0].b) ??
        this.sketch.points.find((p) => p.id !== lineEnts[0].a && p.id !== lineEnts[0].b)?.id;
      if (midPt !== undefined) {
        added = { kind: 'midpoint', id, mid: midPt, a: lineEnts[0].a, b: lineEnts[0].b };
      }
    }

    if (!added) {
      return `Perlu geometri pendukung untuk constraint "${kind}"`;
    }
    this.sketch.constraints.push(added);
    await this.solveNow();
    return `+ constraint ${kind} (#${id})`;
  }

  async injectConflictDemo(): Promise<void> {
    const firstLine = this.sketch.entities.find(
      (e): e is Extract<typeof e, { kind: 'line' }> => e.kind === 'line',
    );
    if (!firstLine) return;
    const pa = this.findPt(firstLine.a);
    const pb = this.findPt(firstLine.b);
    const len = pa && pb ? Math.hypot(pb.x - pa.x, pb.y - pa.y) : 60;
    this.sketch.constraints.push({
      kind: 'distance',
      id: this.nextConstraintId(),
      a: firstLine.a,
      b: firstLine.b,
      length_mm: Math.round(len + 25),
    });
    await this.solveNow();
  }

  private findPt(id: number): SketchPointVar | undefined {
    return this.sketch.points.find((p) => p.id === id);
  }

  private worldToScreen(x: number, y: number): [number, number] {
    return [
      this.width * 0.5 + this.panX + x * this.scalePxPerMm,
      this.height * 0.5 + this.panY - y * this.scalePxPerMm,
    ];
  }

  private screenToWorld(sx: number, sy: number): { x: number; y: number } {
    return {
      x: (sx - this.width * 0.5 - this.panX) / this.scalePxPerMm,
      y: -(sy - this.height * 0.5 - this.panY) / this.scalePxPerMm,
    };
  }

  private hitTestPoint(sx: number, sy: number): SketchPointVar | null {
    for (const p of this.sketch.points) {
      const [px, py] = this.worldToScreen(p.x, p.y);
      if (Math.hypot(sx - px, sy - py) <= 10) return p;
    }
    return null;
  }

  private hitTestEntity(sx: number, sy: number): number | null {
    for (const e of this.sketch.entities) {
      if (e.kind === 'line') {
        const a = this.findPt(e.a);
        const b = this.findPt(e.b);
        if (!a || !b) continue;
        const [ax, ay] = this.worldToScreen(a.x, a.y);
        const [bx, by] = this.worldToScreen(b.x, b.y);
        const dx = bx - ax;
        const dy = by - ay;
        const len2 = dx * dx + dy * dy;
        const t = len2 > 1e-4 ? Math.max(0, Math.min(1, ((sx - ax) * dx + (sy - ay) * dy) / len2)) : 0;
        const d = Math.hypot(sx - (ax + t * dx), sy - (ay + t * dy));
        if (d <= 8) return e.id;
      } else {
        const c = this.findPt(e.center);
        if (!c) continue;
        const [cx, cy] = this.worldToScreen(c.x, c.y);
        const rPx = e.radius_mm * this.scalePxPerMm;
        if (Math.abs(Math.hypot(sx - cx, sy - cy) - rPx) <= 8) return e.id;
      }
    }
    return null;
  }

  private bindEvents(): void {
    this.canvas.addEventListener('pointerdown', (e) => {
      const rect = this.canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;
      const w = this.screenToWorld(sx, sy);
      const hitPt = this.hitTestPoint(sx, sy);

      if (this.tool === 'select') {
        if (hitPt) {
          this.selectedPointIds = e.shiftKey
            ? [...new Set([...this.selectedPointIds, hitPt.id])]
            : [hitPt.id];
          if (!hitPt.fixed) {
            this.draggingPointId = hitPt.id;
            this.canvas.setPointerCapture(e.pointerId);
          }
          this.render();
          return;
        }
        const hitEnt = this.hitTestEntity(sx, sy);
        if (hitEnt !== null) {
          this.selectedEntityIds = e.shiftKey
            ? [...new Set([...this.selectedEntityIds, hitEnt])]
            : [hitEnt];
        } else {
          this.selectedPointIds = [];
          this.selectedEntityIds = [];
        }
        this.render();
        return;
      }

      const ptData = hitPt ? { x: hitPt.x, y: hitPt.y, existingId: hitPt.id } : { x: w.x, y: w.y };
      this.pendingPts.push(ptData);

      if (this.tool === 'line' && this.pendingPts.length === 2) {
        const p1 = this.ensurePoint(this.pendingPts[0].x, this.pendingPts[0].y, this.pendingPts[0].existingId);
        const p2 = this.ensurePoint(this.pendingPts[1].x, this.pendingPts[1].y, this.pendingPts[1].existingId);
        this.sketch.entities.push({ kind: 'line', id: this.nextEntityId(), a: p1.id, b: p2.id });
        this.pendingPts = [];
        void this.solveNow();
      } else if (this.tool === 'rect' && this.pendingPts.length === 2) {
        const [c1, c2] = this.pendingPts;
        const p1 = this.ensurePoint(c1.x, c1.y);
        const p2 = this.ensurePoint(c2.x, c1.y);
        const p3 = this.ensurePoint(c2.x, c2.y);
        const p4 = this.ensurePoint(c1.x, c2.y);
        const eBase = this.nextEntityId();
        this.sketch.entities.push(
          { kind: 'line', id: eBase, a: p1.id, b: p2.id },
          { kind: 'line', id: eBase + 1, a: p2.id, b: p3.id },
          { kind: 'line', id: eBase + 2, a: p3.id, b: p4.id },
          { kind: 'line', id: eBase + 3, a: p4.id, b: p1.id },
        );
        const cBase = this.nextConstraintId();
        this.sketch.constraints.push(
          { kind: 'horizontal', id: cBase, a: p1.id, b: p2.id },
          { kind: 'vertical', id: cBase + 1, a: p2.id, b: p3.id },
          { kind: 'horizontal', id: cBase + 2, a: p4.id, b: p3.id },
          { kind: 'vertical', id: cBase + 3, a: p1.id, b: p4.id },
        );
        this.pendingPts = [];
        void this.solveNow();
      } else if (this.tool === 'circle' && this.pendingPts.length === 2) {
        const [cc, rim] = this.pendingPts;
        const cp = this.ensurePoint(cc.x, cc.y, cc.existingId);
        const r = Math.max(2, Math.hypot(rim.x - cp.x, rim.y - cp.y));
        const cid = this.nextCircleId();
        this.sketch.circles.push({ id: cid, center: cp.id, radius_mm: r, fixed_radius: false });
        this.sketch.entities.push({
          kind: 'circle',
          id: this.nextEntityId(),
          center: cp.id,
          circle_var: cid,
          radius_mm: r,
        });
        this.pendingPts = [];
        void this.solveNow();
      } else if (this.tool === 'arc' && this.pendingPts.length === 3) {
        const [cc, s, en] = this.pendingPts;
        const cp = this.ensurePoint(cc.x, cc.y, cc.existingId);
        const r = Math.max(2, Math.hypot(s.x - cp.x, s.y - cp.y));
        const pa = this.ensurePoint(s.x, s.y, s.existingId);
        const aEnd = Math.atan2(en.y - cp.y, en.x - cp.x);
        const pb = this.ensurePoint(cp.x + r * Math.cos(aEnd), cp.y + r * Math.sin(aEnd));
        const cid = this.nextCircleId();
        this.sketch.circles.push({ id: cid, center: cp.id, radius_mm: r, fixed_radius: false });
        this.sketch.entities.push({
          kind: 'arc',
          id: this.nextEntityId(),
          center: cp.id,
          a: pa.id,
          b: pb.id,
          circle_var: cid,
          radius_mm: r,
        });
        this.pendingPts = [];
        void this.solveNow();
      }
      this.render();
    });

    this.canvas.addEventListener('pointermove', (e) => {
      const rect = this.canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;
      this.cursorMm = this.screenToWorld(sx, sy);
      if (this.draggingPointId !== null) {
        const pt = this.findPt(this.draggingPointId);
        if (pt && !pt.fixed) {
          pt.x = this.cursorMm.x;
          pt.y = this.cursorMm.y;
          this.render();
        }
      } else if (this.pendingPts.length > 0) {
        this.render();
      }
    });

    this.canvas.addEventListener('pointerup', () => {
      if (this.draggingPointId !== null) {
        this.draggingPointId = null;
        void this.solveNow();
      }
    });

    this.canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        this.scalePxPerMm = Math.max(0.8, Math.min(20, this.scalePxPerMm * (e.deltaY > 0 ? 0.9 : 1.11)));
        this.render();
      },
      { passive: false },
    );
  }

  getConflictingConstraintIds(): Set<number> {
    const st = this.lastReport?.result.status ?? this.sketch.last_status;
    if (st && st.status === 'conflicting') {
      return new Set(st.conflicting_constraints);
    }
    return new Set();
  }

  render(): void {
    const ctx = this.ctx;
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Background
    ctx.fillStyle = this.theme.canvas;
    ctx.fillRect(0, 0, this.width, this.height);

    // Neutral crisp adaptive grid (0.5 px snapping)
    const stepMm = this.scalePxPerMm < 2.2 ? 20 : this.scalePxPerMm > 8 ? 5 : 10;
    const minX = Math.floor(this.screenToWorld(0, this.height).x / stepMm) * stepMm;
    const maxX = Math.ceil(this.screenToWorld(this.width, 0).x / stepMm) * stepMm;
    const minY = Math.floor(this.screenToWorld(0, this.height).y / stepMm) * stepMm;
    const maxY = Math.ceil(this.screenToWorld(this.width, 0).y / stepMm) * stepMm;

    ctx.lineWidth = 1;
    for (let x = minX; x <= maxX; x += stepMm) {
      const [sx] = this.worldToScreen(x, 0);
      const px = Math.round(sx) + 0.5;
      ctx.strokeStyle = x % (stepMm * 5) === 0 ? this.theme.gridMajor : this.theme.gridMinor;
      ctx.beginPath();
      ctx.moveTo(px, 0);
      ctx.lineTo(px, this.height);
      ctx.stroke();
    }
    for (let y = minY; y <= maxY; y += stepMm) {
      const [, sy] = this.worldToScreen(0, y);
      const py = Math.round(sy) + 0.5;
      ctx.strokeStyle = y % (stepMm * 5) === 0 ? this.theme.gridMajor : this.theme.gridMinor;
      ctx.beginPath();
      ctx.moveTo(0, py);
      ctx.lineTo(this.width, py);
      ctx.stroke();
    }

    // Plane axes through origin
    const [ox, oy] = this.worldToScreen(0, 0);
    ctx.lineWidth = 1.4;
    ctx.strokeStyle = this.theme.axisX;
    ctx.beginPath();
    ctx.moveTo(0, Math.round(oy) + 0.5);
    ctx.lineTo(this.width, Math.round(oy) + 0.5);
    ctx.stroke();

    ctx.strokeStyle = this.theme.axisY;
    ctx.beginPath();
    ctx.moveTo(Math.round(ox) + 0.5, 0);
    ctx.lineTo(Math.round(ox) + 0.5, this.height);
    ctx.stroke();

    // Closed-loop translucent fill (Stage 3C Extrude/Revolve preview)
    const loops: ClosedLoop[] = this.lastReport?.closed_loops ?? this.sketch.closed_loops ?? [];
    const st = this.lastReport?.result.status ?? this.sketch.last_status;
    const baseColor = statusColor(st);
    const conflictIds = this.getConflictingConstraintIds();
    const conflictPts = new Set<number>();
    for (const c of this.sketch.constraints) {
      if (!conflictIds.has(c.id)) continue;
      if ('a' in c) conflictPts.add(c.a);
      if ('b' in c) conflictPts.add(c.b);
      if ('line_a' in c) conflictPts.add(c.line_a);
      if ('line_b' in c) conflictPts.add(c.line_b);
    }

    for (const lp of loops) {
      ctx.save();
      ctx.fillStyle = `${baseColor}18`;
      if (lp.is_circle) {
        const cir = this.sketch.entities.find((e) => e.id === lp.segment_ids[0] && e.kind === 'circle');
        if (cir && cir.kind === 'circle') {
          const cp = this.findPt(cir.center);
          if (cp) {
            const [cx, cy] = this.worldToScreen(cp.x, cp.y);
            ctx.beginPath();
            ctx.arc(cx, cy, cir.radius_mm * this.scalePxPerMm, 0, Math.PI * 2);
            ctx.fill();
          }
        }
      } else if (lp.point_ids.length >= 3) {
        ctx.beginPath();
        lp.point_ids.forEach((pid, i) => {
          const p = this.findPt(pid);
          if (!p) return;
          const [px, py] = this.worldToScreen(p.x, p.y);
          if (i === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        });
        ctx.closePath();
        ctx.fill();
      }
      ctx.restore();
    }

    // Geometry entities colored by live solver status
    for (const ent of this.sketch.entities) {
      const isSelected = this.selectedEntityIds.includes(ent.id);
      const isConflictSeg =
        ent.kind === 'line' && conflictPts.has(ent.a) && conflictPts.has(ent.b);
      ctx.strokeStyle = isConflictSeg ? '#dc2626' : isSelected ? this.theme.highlight : baseColor;
      ctx.lineWidth = isConflictSeg ? 3.2 : isSelected ? 2.8 : 2.1;

      if (ent.kind === 'line') {
        const a = this.findPt(ent.a);
        const b = this.findPt(ent.b);
        if (!a || !b) continue;
        const [ax, ay] = this.worldToScreen(a.x, a.y);
        const [bx, by] = this.worldToScreen(b.x, b.y);
        ctx.beginPath();
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
        ctx.stroke();
      } else if (ent.kind === 'circle') {
        const cp = this.findPt(ent.center);
        if (!cp) continue;
        const [cx, cy] = this.worldToScreen(cp.x, cp.y);
        ctx.beginPath();
        ctx.arc(cx, cy, ent.radius_mm * this.scalePxPerMm, 0, Math.PI * 2);
        ctx.stroke();
      } else if (ent.kind === 'arc') {
        const cp = this.findPt(ent.center);
        const pa = this.findPt(ent.a);
        const pb = this.findPt(ent.b);
        if (!cp || !pa || !pb) continue;
        const [cx, cy] = this.worldToScreen(cp.x, cp.y);
        const a0 = Math.atan2(-(pa.y - cp.y), pa.x - cp.x);
        const a1 = Math.atan2(-(pb.y - cp.y), pb.x - cp.x);
        ctx.beginPath();
        ctx.arc(cx, cy, ent.radius_mm * this.scalePxPerMm, a0, a1, true);
        ctx.stroke();
      }
    }

    // Constraint badges directly on sketch canvas
    ctx.font = 'bold 10px ui-sans-serif, system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const c of this.sketch.constraints) {
      let lx = 0;
      let ly = 0;
      let label = '';
      if (c.kind === 'horizontal' || c.kind === 'vertical' || c.kind === 'distance') {
        const pa = this.findPt(c.a);
        const pb = this.findPt(c.b);
        if (!pa || !pb) continue;
        lx = 0.5 * (pa.x + pb.x);
        ly = 0.5 * (pa.y + pb.y) + (c.kind === 'distance' ? 4 : -4);
        label = c.kind === 'horizontal' ? 'H' : c.kind === 'vertical' ? 'V' : `${c.length_mm.toFixed(0)}mm`;
      } else if (c.kind === 'radius') {
        const cv = this.sketch.circles.find((x) => x.id === c.circle);
        const cp = cv ? this.findPt(cv.center) : undefined;
        if (!cp) continue;
        lx = cp.x;
        ly = cp.y + (cv?.radius_mm ?? 10) + 4;
        label = `R${c.radius_mm.toFixed(0)}`;
      } else if (c.kind === 'tangent') {
        const pa = this.findPt(c.line_a);
        const pb = this.findPt(c.line_b);
        if (!pa || !pb) continue;
        lx = 0.5 * (pa.x + pb.x);
        ly = 0.5 * (pa.y + pb.y) + 5;
        label = 'TAN';
      } else if (c.kind === 'midpoint') {
        const mp = this.findPt(c.mid);
        if (!mp) continue;
        lx = mp.x;
        ly = mp.y + 4;
        label = 'MID';
      } else if (c.kind === 'concentric') {
        const cv = this.sketch.circles.find((x) => x.id === c.circle_a);
        const cp = cv ? this.findPt(cv.center) : undefined;
        if (!cp) continue;
        lx = cp.x;
        ly = cp.y - 5;
        label = 'CON';
      } else if (c.kind === 'angle') {
        const pa = this.findPt(c.a1);
        if (!pa) continue;
        lx = pa.x + 8;
        ly = pa.y + 6;
        label = `${((c.angle_rad * 180) / Math.PI).toFixed(0)}°`;
      } else {
        continue;
      }

      const [sx, sy] = this.worldToScreen(lx, ly);
      const isBad = conflictIds.has(c.id);
      const w = Math.max(18, ctx.measureText(label).width + 8);
      ctx.fillStyle = isBad ? '#dc2626' : this.theme.panel;
      ctx.strokeStyle = isBad ? '#7f1d1d' : baseColor;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.roundRect(sx - w * 0.5, sy - 8, w, 16, 4);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = isBad ? '#ffffff' : this.theme.text;
      ctx.fillText(label, sx, sy + 0.5);
    }

    // Rubber-band preview while drawing
    if (this.pendingPts.length > 0) {
      const [sx0, sy0] = this.worldToScreen(this.pendingPts[0].x, this.pendingPts[0].y);
      const [sx1, sy1] = this.worldToScreen(this.cursorMm.x, this.cursorMm.y);
      ctx.save();
      ctx.strokeStyle = this.theme.highlight;
      ctx.setLineDash([5, 4]);
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      if (this.tool === 'rect') {
        ctx.rect(Math.min(sx0, sx1), Math.min(sy0, sy1), Math.abs(sx1 - sx0), Math.abs(sy1 - sy0));
      } else if (this.tool === 'circle' || this.tool === 'arc') {
        ctx.arc(sx0, sy0, Math.hypot(sx1 - sx0, sy1 - sy0), 0, Math.PI * 2);
      } else {
        ctx.moveTo(sx0, sy0);
        ctx.lineTo(sx1, sy1);
      }
      ctx.stroke();
      ctx.restore();
    }

    // Draggable vertex handles
    for (const p of this.sketch.points) {
      const [sx, sy] = this.worldToScreen(p.x, p.y);
      const sel = this.selectedPointIds.includes(p.id);
      ctx.fillStyle = p.fixed ? '#111827' : sel ? this.theme.highlight : baseColor;
      ctx.strokeStyle = this.theme.canvas;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      if (p.fixed) {
        ctx.rect(sx - 4.5, sy - 4.5, 9, 9);
      } else {
        ctx.arc(sx, sy, sel ? 5.2 : 4.2, 0, Math.PI * 2);
      }
      ctx.fill();
      ctx.stroke();
    }
  }
}
