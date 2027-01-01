export type DisplayUnit = 'mm' | 'cm' | 'm' | 'in' | 'ft';
export type PaperSize = 'A4' | 'A3' | 'A2' | 'A1' | 'A0';
export type PaperOrientation = 'portrait' | 'landscape';
export type ProjectionAngle = 'first_angle_iso_sni' | 'third_angle_ansi';
export type ViewPreset = 'iso' | 'top' | 'front' | 'right';
export type UiMode = 'simple' | 'full';
export type Locale = 'id' | 'en';
export type ThemeName = 'light' | 'dark' | 'custom';
export type ToolId =
  | 'select'
  | 'line'
  | 'polyline'
  | 'circle'
  | 'arc'
  | 'ellipse'
  | 'polygon'
  | 'spline'
  | 'move'
  | 'copy'
  | 'rotate'
  | 'scale'
  | 'mirror'
  | 'offset'
  | 'trim'
  | 'extend'
  | 'fillet'
  | 'chamfer'
  | 'delete';
export type RibbonTabId = 'home' | 'draw' | 'edit' | 'model' | 'annotate' | 'view' | 'file' | 'ai';
export type SnapKind = 'endpoint' | 'midpoint' | 'center' | 'quadrant' | 'intersection' | 'nearest';

export interface SnapCandidate {
  point: Point2;
  kind: SnapKind;
  entity_id?: string | null;
}

export interface Point2 {
  x: number;
  y: number;
}

export interface Point3 {
  x: number;
  y: number;
  z: number;
}

export interface ColorRgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

export type LineType = 'continuous' | 'dashed' | 'dash_dot' | 'dotted' | 'center' | 'hidden';
export type HatchPattern = 'diagonal' | 'cross' | 'horizontal' | 'vertical' | 'grid';
export type LayoutMode = 'model' | 'paper';
export type DockTab = 'objects' | 'layers' | 'blocks';

export interface PaperLayout {
  scale_denom: number;
  viewport_center_mm: Point2;
  show_border: boolean;
  show_title_block: boolean;
  drawn_by: string;
  drawing_no: string;
  revision: string;
}

export interface BlockDef {
  id: string;
  name: string;
  base_point: Point2;
  entities: EntityKind[];
  description?: string;
}

export interface Layer {
  id: string;
  name: string;
  color: ColorRgba;
  visible: boolean;
  locked: boolean;
  lineweight_mm: number;
  linetype?: LineType;
}

export interface RationaleNote {
  reason: string;
  standard_ref?: string;
  warn_on_change: boolean;
}

export type EntityKind =
  | { type: 'line2_d'; start: Point2; end: Point2 }
  | { type: 'circle2_d'; center: Point2; radius_mm: number }
  | { type: 'polyline2_d'; points: Point2[]; closed: boolean }
  | { type: 'arc2_d'; center: Point2; radius_mm: number; start_angle_rad: number; end_angle_rad: number }
  | { type: 'ellipse2_d'; center: Point2; rx_mm: number; ry_mm: number; rotation_rad: number }
  | { type: 'polygon2_d'; center: Point2; radius_mm: number; sides: number; rotation_rad: number }
  | { type: 'spline2_d'; control_points: Point2[]; closed: boolean }
  | { type: 'dimension_linear'; p1: Point2; p2: Point2; offset_mm: number; text_override?: string }
  | { type: 'dimension_radius'; center: Point2; radius_mm: number; angle_rad: number; is_diameter: boolean; text_override?: string }
  | { type: 'dimension_angular'; vertex: Point2; p1: Point2; p2: Point2; radius_mm: number; text_override?: string }
  | { type: 'text2_d'; position: Point2; text: string; height_mm: number; rotation_rad: number }
  | { type: 'leader2_d'; points: Point2[]; text: string; height_mm: number }
  | { type: 'hatch2_d'; boundary: Point2[]; pattern: HatchPattern; spacing_mm: number; angle_rad: number }
  | { type: 'block_ref'; block_id: string; position: Point2; scale: number; rotation_rad: number };

export interface Entity {
  id: string;
  layer_id: string;
  kind: EntityKind;
  rationale?: RationaleNote;
}

export interface DocumentMetadata {
  title: string;
  author: string;
  schema_version: number;
  created_at: string;
  modified_at: string;
  display_unit: DisplayUnit;
  paper_size: PaperSize;
  paper_orientation: PaperOrientation;
  projection_angle: ProjectionAngle;
  layout_mode?: LayoutMode;
  paper_layout?: PaperLayout;
}

export interface DocumentModel {
  metadata: DocumentMetadata;
  origin: { offset_mm: Point3 };
  active_layer_id: string;
  layers: Record<string, Layer>;
  entities: Record<string, Entity>;
  blocks?: Record<string, BlockDef>;
}

export interface RenderSegment {
  entity_id: string;
  start_gpu: [number, number, number];
  end_gpu: [number, number, number];
  color: ColorRgba;
  lineweight_mm: number;
  linetype?: LineType;
}

export interface RenderText {
  entity_id: string;
  position_gpu: [number, number, number];
  text: string;
  height_mm: number;
  rotation_rad: number;
  color: ColorRgba;
}

export interface RenderScene {
  origin_offset_mm: Point3;
  segments: RenderSegment[];
  texts?: RenderText[];
  total_entities: number;
  visible_entities: number;
}

export interface CommandLogItem {
  id: string;
  source: string;
  command: string;
  label?: string;
}

export interface ServerState {
  app_name: string;
  document: DocumentModel;
  paper_dimensions_mm: [number, number];
  render_scene: RenderScene;
  undo_len: number;
  redo_len: number;
  preview_active: boolean;
  entity_count: number;
  layer_count: number;
  recent_commands: CommandLogItem[];
  current_file_path: string | null;
  macro_recording: boolean;
}

export interface ThemeTokens {
  ribbon: string;
  canvas: string;
  gridMajor: string;
  gridMinor: string;
  axisX: string;
  axisY: string;
  axisZ: string;
  panel: string;
  text: string;
  highlight: string;
}

export const UNIT_MM_FACTOR: Record<DisplayUnit, number> = {
  mm: 1,
  cm: 10,
  m: 1000,
  in: 25.4,
  ft: 304.8,
};

export function formatMm(mm: number, unit: DisplayUnit, decimals = 2): string {
  const val = mm / UNIT_MM_FACTOR[unit];
  return `${val.toFixed(decimals)} ${unit}`;
}
