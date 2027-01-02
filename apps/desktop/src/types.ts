export type DisplayUnit = 'mm' | 'cm' | 'm' | 'in' | 'ft';
export type PaperSize = 'A4' | 'A3' | 'A2' | 'A1' | 'A0';
export type PaperOrientation = 'portrait' | 'landscape';
export type ProjectionAngle = 'first_angle_iso_sni' | 'third_angle_ansi';
export type ViewPreset = 'iso' | 'top' | 'front' | 'right';
export type UiMode = 'simple' | 'full';
export type WorkspaceProfile = 'default_3d' | 'default_2d' | 'classic_2d';
export type Projection3DMode = 'perspective' | 'orthographic';
export type Locale = 'id' | 'en';
export type ThemeName = 'light' | 'dark' | 'custom';
export type ToolId =
  | 'select'
  | 'line'
  | 'polyline'
  | 'rect'
  | 'circle'
  | 'arc'
  | 'ellipse'
  | 'polygon'
  | 'spline'
  | 'xline'
  | 'ray'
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
  | 'measure'
  | 'match_prop'
  | 'delete';
export type RibbonTabId =
  | 'home'
  | 'draw'
  | 'edit'
  | 'model'
  | 'annotate'
  | 'layers_blocks'
  | 'inspect_clean'
  | 'paper_plot'
  | 'view'
  | 'file'
  | 'ai';
export type SnapKind =
  | 'endpoint'
  | 'midpoint'
  | 'center'
  | 'quadrant'
  | 'intersection'
  | 'perpendicular'
  | 'tangent'
  | 'nearest';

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
export type DockTab = 'objects' | 'layers' | 'blocks' | 'features' | 'constraints';

export type PrimitiveSpec =
  | { shape: 'box'; width_mm: number; depth_mm: number; height_mm: number }
  | { shape: 'cylinder'; radius_mm: number; height_mm: number; segments?: number }
  | { shape: 'sphere'; radius_mm: number; rings?: number; segments?: number }
  | { shape: 'cone'; base_radius_mm: number; top_radius_mm?: number; height_mm: number; segments?: number };

export interface TopoRef {
  feature_id: string;
  kind: 'vertex' | 'edge' | 'face' | 'solid';
  role: string;
  local_index: number;
  signature_hash: number;
}

export type SketchPlane =
  | { plane_type: 'xy' }
  | { plane_type: 'xz' }
  | { plane_type: 'yz' }
  | { plane_type: 'planar_face'; target: TopoRef; origin_mm: Point3; normal: [number, number, number] };

export interface SketchPointVar {
  id: number;
  x: number;
  y: number;
  fixed: boolean;
}

export interface SketchCircleVar {
  id: number;
  center: number;
  radius_mm: number;
  fixed_radius: boolean;
}

export type SketchPrimitive2D =
  | { kind: 'line'; id: number; a: number; b: number }
  | { kind: 'circle'; id: number; center: number; circle_var: number; radius_mm: number }
  | { kind: 'arc'; id: number; center: number; a: number; b: number; circle_var: number; radius_mm: number };

export type SketchConstraint2D =
  | { kind: 'fixed_point'; id: number; point: number; x: number; y: number }
  | { kind: 'coincident'; id: number; a: number; b: number }
  | { kind: 'horizontal'; id: number; a: number; b: number }
  | { kind: 'vertical'; id: number; a: number; b: number }
  | { kind: 'distance'; id: number; a: number; b: number; length_mm: number }
  | { kind: 'parallel'; id: number; a1: number; a2: number; b1: number; b2: number }
  | { kind: 'perpendicular'; id: number; a1: number; a2: number; b1: number; b2: number }
  | { kind: 'equal_length'; id: number; a1: number; a2: number; b1: number; b2: number }
  | { kind: 'radius'; id: number; circle: number; radius_mm: number }
  | { kind: 'tangent'; id: number; line_a: number; line_b: number; circle: number }
  | { kind: 'concentric'; id: number; circle_a: number; circle_b: number }
  | { kind: 'angle'; id: number; a1: number; a2: number; b1: number; b2: number; angle_rad: number }
  | { kind: 'midpoint'; id: number; mid: number; a: number; b: number };

export interface ClosedLoop {
  segment_ids: number[];
  point_ids: number[];
  signed_area_mm2: number;
  perimeter_mm: number;
  winding: 'ccw' | 'cw';
  is_circle: boolean;
}

export interface SketchData {
  plane: SketchPlane;
  points: SketchPointVar[];
  circles: SketchCircleVar[];
  entities: SketchPrimitive2D[];
  constraints: SketchConstraint2D[];
  last_status?: SolveStatus | null;
  closed_loops?: ClosedLoop[];
}

export interface SketchSolveReport {
  sketch: SketchData;
  result: {
    status: SolveStatus;
    iterations: number;
    max_residual: number;
    variable_count: number;
    equation_count: number;
    rank: number;
    dof: number;
  };
  closed_loops: ClosedLoop[];
}

export type ExtrudeOp = 'pad' | 'cut';

export type RevolveAxis =
  | { axis_type: 'sketch_y' }
  | { axis_type: 'sketch_x' }
  | { axis_type: 'custom'; origin_mm: Point3; direction: [number, number, number] };

export type BooleanKind = 'union' | 'subtract' | 'intersect';

export type EdgeModifySpec =
  | { modify_type: 'fillet'; radius_mm: number; segments?: number }
  | { modify_type: 'chamfer'; distance_mm: number };

export type DagNodeKind =
  | { node_type: 'parameter'; value_mm: number }
  | { node_type: 'solid_primitive'; primitive: PrimitiveSpec; origin_mm: Point3; color: [number, number, number, number] }
  | { node_type: 'reference_feature'; target: TopoRef }
  | { node_type: 'sketch_feature'; sketch: SketchData }
  | {
      node_type: 'extrude_feature';
      sketch_node: string;
      loop_index: number;
      depth_mm: number;
      op: ExtrudeOp;
      target_solid?: string | null;
      color: [number, number, number, number];
    }
  | {
      node_type: 'revolve_feature';
      sketch_node: string;
      loop_index: number;
      axis: RevolveAxis;
      angle_rad: number;
      color: [number, number, number, number];
    }
  | {
      node_type: 'boolean_feature';
      kind: BooleanKind;
      base_solid: string;
      tool_solid: string;
      color: [number, number, number, number];
    }
  | {
      node_type: 'edge_modify_feature';
      target_solid: string;
      target_edges: TopoRef[];
      spec: EdgeModifySpec;
      color: [number, number, number, number];
    };

export interface FeatureNode {
  id: string;
  name: string;
  kind: DagNodeKind;
  depends_on: string[];
  visible: boolean;
  suppressed?: boolean;
  dirty: boolean;
  eval_count: number;
}

export interface FeatureDag {
  nodes: Record<string, FeatureNode>;
  order: string[];
  total_recomputes: number;
  rollback_index?: number | null;
}

export interface MeshCacheStats {
  hits: number;
  misses: number;
  cached_entries: number;
  kernel_backend: string;
}

export interface PickHit {
  triangle_index: number;
  face_id: number;
  distance_mm: number;
  hit_point_rte: [number, number, number];
  normal?: [number, number, number];
  topo_ref?: TopoRef | null;
  face_origin_mm?: [number, number, number] | null;
}

export type SolveStatus =
  | { status: 'under_constrained'; dof: number }
  | { status: 'fully_constrained' }
  | { status: 'over_constrained'; redundant: number }
  | { status: 'conflicting'; max_residual: number; conflicting_constraints: number[] };

export interface SolverDemoResponse {
  mode: string;
  result: {
    status: SolveStatus;
    iterations: number;
    max_residual: number;
    equation_count: number;
    variable_count: number;
    rank: number;
    dof: number;
  };
}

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
  | { type: 'block_ref'; block_id: string; position: Point2; scale: number; rotation_rad: number }
  | { type: 'xline2_d'; origin: Point2; direction: Point2 }
  | { type: 'ray2_d'; origin: Point2; direction: Point2 };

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
  feature_dag?: FeatureDag;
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

export interface RenderInfiniteGuide {
  entity_id: string;
  origin_gpu: [number, number, number];
  dir_gpu: [number, number, number];
  bidirectional: boolean;
  color: ColorRgba;
}

export interface RenderScene {
  origin_offset_mm: Point3;
  segments: RenderSegment[];
  texts?: RenderText[];
  guides?: RenderInfiniteGuide[];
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
  mesh_cache_stats?: MeshCacheStats;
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
