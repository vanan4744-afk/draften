import { invoke as tauriInvoke, isTauri } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { open as tauriDialogOpen, save as tauriDialogSave } from '@tauri-apps/plugin-dialog';
import type {
  BooleanKind,
  DisplayUnit,
  EdgeModifySpec,
  ExtrudeOp,
  PaperOrientation,
  PaperSize,
  PickHit,
  PrimitiveSpec,
  ProjectionAngle,
  RevolveAxis,
  ServerState,
  SketchData,
  SketchSolveReport,
  SolverDemoResponse,
  TopoRef,
} from './types';

function getInternalsInvoke():
  | ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>)
  | null {
  const win = window as unknown as {
    __TAURI_INTERNALS__?: {
      invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
    };
  };
  return typeof win.__TAURI_INTERNALS__?.invoke === 'function'
    ? win.__TAURI_INTERNALS__.invoke
    : null;
}

export function isTauriRuntime(): boolean {
  return isTauri() || getInternalsInvoke() !== null;
}

async function callTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri() || getInternalsInvoke() !== null) {
    return tauriInvoke<T>(cmd, args);
  }
  throw new Error(`Tauri runtime unavailable for command: ${cmd}`);
}

export async function openNativeFileDialog(
  filters: Array<{ name: string; extensions: string[] }>,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const picked = await tauriDialogOpen({ multiple: false, directory: false, filters });
  if (typeof picked === 'string' && picked.trim().length > 0) return picked;
  return null;
}

export async function saveNativeFileDialog(
  defaultPath: string,
  filters: Array<{ name: string; extensions: string[] }>,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const picked = await tauriDialogSave({ defaultPath, filters });
  if (typeof picked === 'string' && picked.trim().length > 0) return picked;
  return null;
}

export async function listenNativeFileDrop(
  onDropPath: (path: string) => void,
): Promise<(() => void) | null> {
  if (!isTauriRuntime()) return null;
  return tauriListen<string>('draften://file-dropped', (evt) => {
    if (typeof evt.payload === 'string' && evt.payload.trim()) {
      onDropPath(evt.payload);
    }
  });
}

function makeEnvelope(payload: Record<string, unknown>, source = 'ui', label?: string) {
  return {
    id: crypto.randomUUID(),
    source,
    timestamp: new Date().toISOString(),
    payload,
    label: label ?? null,
  };
}

async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const resp = await fetch(url, {
    ...init,
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
  });
  const text = await resp.text();
  let parsed: (T & { error?: string }) | null = null;
  if (text) {
    try {
      parsed = JSON.parse(text) as T & { error?: string };
    } catch {
      parsed = null;
    }
  }
  if (!resp.ok) {
    throw new Error(parsed?.error ?? `HTTP ${resp.status}: ${text || resp.statusText}`);
  }
  if (parsed === null) {
    throw new Error(`Invalid empty response from ${url}`);
  }
  return parsed;
}

async function invokeOrFetch<T>(
  tauriCmd: string,
  tauriArgs: Record<string, unknown> | undefined,
  url: string,
  init?: RequestInit,
): Promise<T> {
  if (isTauriRuntime()) {
    return callTauri<T>(tauriCmd, tauriArgs);
  }
  return requestJson<T>(url, init);
}

async function execEnvelope(envelope: Record<string, unknown>): Promise<ServerState> {
  const res = await invokeOrFetch<{ state: ServerState }>(
    'execute_command',
    { envelope },
    '/api/execute',
    {
      method: 'POST',
      body: JSON.stringify(envelope),
    },
  );
  return res.state;
}

export const draftenApi = {
  async health(): Promise<boolean> {
    if (isTauriRuntime()) {
      try {
        const res = await callTauri<{ ok?: boolean }>('health_check');
        return Boolean(res?.ok);
      } catch {
        return false;
      }
    }
    try {
      const res = await fetch('/api/health');
      return res.ok;
    } catch {
      return false;
    }
  },

  getState(): Promise<ServerState> {
    return invokeOrFetch<ServerState>('get_state', undefined, '/api/state');
  },

  newDocument(title: string): Promise<ServerState> {
    return invokeOrFetch<ServerState>('new_document', { title }, '/api/new', {
      method: 'POST',
      body: JSON.stringify({ title }),
    });
  },

  addLine2D(
    x1: number,
    y1: number,
    x2: number,
    y2: number,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_line2_d',
          start: { x: x1, y: y1 },
          end: { x: x2, y: y2 },
        },
        source,
        `Line (${x1.toFixed(1)},${y1.toFixed(1)})→(${x2.toFixed(1)},${y2.toFixed(1)})`,
      ),
    );
  },

  addCircle2D(
    cx: number,
    cy: number,
    radiusMm: number,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_circle2_d',
          center: { x: cx, y: cy },
          radius_mm: radiusMm,
        },
        source,
        `Circle (${cx.toFixed(1)},${cy.toFixed(1)}) r=${radiusMm.toFixed(1)}`,
      ),
    );
  },

  deleteEntity(id: string): Promise<ServerState> {
    return execEnvelope(makeEnvelope({ cmd: 'delete_entity', id }, 'ui', 'Delete entity'));
  },

  setDisplayUnit(unit: DisplayUnit): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'set_display_unit', unit }, 'ui', `Unit → ${unit}`),
    );
  },

  setPaper(size: PaperSize, orientation: PaperOrientation): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'set_paper', size, orientation }, 'ui', `Paper → ${size}`),
    );
  },

  setProjection(angle: ProjectionAngle): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'set_projection_angle', angle }, 'ui', `Projection → ${angle}`),
    );
  },

  undo(): Promise<{ undone: string; state: ServerState }> {
    return invokeOrFetch('undo_command', undefined, '/api/undo', { method: 'POST' });
  },

  redo(): Promise<{ redone: string; state: ServerState }> {
    return invokeOrFetch('redo_command', undefined, '/api/redo', { method: 'POST' });
  },

  beginPreview(label: string, source = 'ai'): Promise<ServerState> {
    return invokeOrFetch<ServerState>(
      'begin_preview',
      { label, source },
      '/api/preview/begin',
      {
        method: 'POST',
        body: JSON.stringify({ source, label }),
      },
    );
  },

  acceptPreview(): Promise<{ accepted: number; state: ServerState }> {
    return invokeOrFetch('accept_preview', undefined, '/api/preview/accept', { method: 'POST' });
  },

  cancelPreview(): Promise<ServerState> {
    return invokeOrFetch<ServerState>('cancel_preview', undefined, '/api/preview/cancel', {
      method: 'POST',
    });
  },

  saveDrf(path: string): Promise<{ saved_path: string; state: ServerState }> {
    return invokeOrFetch('save_drf', { path }, '/api/save', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },

  loadDrf(path: string): Promise<{
    migrated_from_version: number | null;
    read_only_newer_version: boolean;
    state: ServerState;
  }> {
    return invokeOrFetch('load_drf', { path }, '/api/load', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },

  async takeStartupNotice(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    try {
      return await callTauri<string | null>('take_startup_notice');
    } catch {
      return null;
    }
  },

  saveDrfBytes(): Promise<{ format: string; bytes_base64: string; bytes_written: number }> {
    return requestJson('/api/save-bytes', { method: 'POST' });
  },

  loadDrfBytes(filename: string, bytesBase64: string): Promise<{
    filename: string;
    migrated_from_version: number | null;
    read_only_newer_version: boolean;
    state: ServerState;
  }> {
    return requestJson('/api/load-bytes', {
      method: 'POST',
      body: JSON.stringify({ filename, bytes_base64: bytesBase64 }),
    });
  },

  exportBytes(
    format: 'dxf' | 'svg' | 'pdf',
  ): Promise<{ format: string; bytes_base64: string; bytes_written: number }> {
    return requestJson('/api/export-bytes', {
      method: 'POST',
      body: JSON.stringify({ format }),
    });
  },

  importBytes(filename: string, bytesBase64: string): Promise<{ format: string; state: ServerState }> {
    return requestJson('/api/import-bytes', {
      method: 'POST',
      body: JSON.stringify({ filename, bytes_base64: bytesBase64 }),
    });
  },

  addEntity2D(kind: Record<string, unknown>, label: string, source = 'ui'): Promise<ServerState> {
    return execEnvelope(makeEnvelope({ cmd: 'add_entity2_d', kind }, source, label));
  },

  moveEntity(id: string, dxMm: number, dyMm: number, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'move_entity', id, dx_mm: dxMm, dy_mm: dyMm },
        source,
        `Move (${dxMm.toFixed(1)},${dyMm.toFixed(1)})`,
      ),
    );
  },

  copyEntity(sourceId: string, dxMm: number, dyMm: number, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'copy_entity', source_id: sourceId, dx_mm: dxMm, dy_mm: dyMm },
        source,
        `Copy (${dxMm.toFixed(1)},${dyMm.toFixed(1)})`,
      ),
    );
  },

  rotateEntity(
    id: string,
    pivot: { x: number; y: number },
    angleRad: number,
    source = 'ui',
  ): Promise<ServerState> {
    const deg = (angleRad * 180) / Math.PI;
    return execEnvelope(
      makeEnvelope(
        { cmd: 'rotate_entity', id, pivot, angle_rad: angleRad },
        source,
        `Rotate ${deg.toFixed(1)}°`,
      ),
    );
  },

  scaleEntity(
    id: string,
    pivot: { x: number; y: number },
    factor: number,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'scale_entity', id, pivot, factor },
        source,
        `Scale ×${factor.toFixed(2)}`,
      ),
    );
  },

  mirrorEntity(
    id: string,
    axisA: { x: number; y: number },
    axisB: { x: number; y: number },
    keepSource = true,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'mirror_entity', id, axis_a: axisA, axis_b: axisB, keep_source: keepSource },
        source,
        'Mirror',
      ),
    );
  },

  offsetEntity(
    sourceId: string,
    distanceMm: number,
    sidePoint: { x: number; y: number },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'offset_entity', source_id: sourceId, distance_mm: distanceMm, side_point: sidePoint },
        source,
        `Offset ${distanceMm.toFixed(1)}mm`,
      ),
    );
  },

  trimEntity(
    targetId: string,
    cutterId: string,
    clickPoint: { x: number; y: number },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'trim_entity', target_id: targetId, cutter_id: cutterId, click_point: clickPoint },
        source,
        'Trim',
      ),
    );
  },

  extendEntity(
    targetId: string,
    boundaryId: string,
    clickPoint: { x: number; y: number },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'extend_entity', target_id: targetId, boundary_id: boundaryId, click_point: clickPoint },
        source,
        'Extend',
      ),
    );
  },

  filletLines(idA: string, idB: string, radiusMm: number, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'fillet_lines', id_a: idA, id_b: idB, radius_mm: radiusMm },
        source,
        `Fillet R=${radiusMm.toFixed(1)}`,
      ),
    );
  },

  chamferLines(
    idA: string,
    idB: string,
    distAMm: number,
    distBMm: number,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'chamfer_lines', id_a: idA, id_b: idB, dist_a_mm: distAMm, dist_b_mm: distBMm },
        source,
        `Chamfer ${distAMm.toFixed(1)}×${distBMm.toFixed(1)}`,
      ),
    );
  },

  snapQuery(
    cursor: { x: number; y: number },
    radiusMm: number,
    anchor?: { x: number; y: number } | null,
  ) {
    return invokeOrFetch<{
      snap: { point: { x: number; y: number }; kind: string; entity_id?: string | null } | null;
    }>(
      'snap_query',
      { cursor, anchor: anchor ?? null, radiusMm },
      '/api/snap',
      {
        method: 'POST',
        body: JSON.stringify({ cursor, anchor: anchor ?? null, radius_mm: radiusMm }),
      },
    );
  },

  createLayer(
    name: string,
    color: { r: number; g: number; b: number; a: number },
    lineweightMm = 0.25,
    linetype = 'continuous',
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'create_layer', name, color, lineweight_mm: lineweightMm, linetype },
        source,
        `+ Layer ${name}`,
      ),
    );
  },

  updateLayer(
    id: string,
    patch: {
      name?: string;
      color?: { r: number; g: number; b: number; a: number };
      visible?: boolean;
      locked?: boolean;
      lineweight_mm?: number;
      linetype?: string;
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(makeEnvelope({ cmd: 'update_layer', id, ...patch }, source, 'Update layer'));
  },

  deleteLayer(id: string, source = 'ui'): Promise<ServerState> {
    return execEnvelope(makeEnvelope({ cmd: 'delete_layer', id }, source, 'Delete layer'));
  },

  setActiveLayer(id: string, source = 'ui'): Promise<ServerState> {
    return execEnvelope(makeEnvelope({ cmd: 'set_active_layer', id }, source, 'Switch layer'));
  },

  defineBlock(
    block: {
      id: string;
      name: string;
      base_point: { x: number; y: number };
      entities: Record<string, unknown>[];
      description?: string;
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'define_block', block }, source, `Block ${block.name}`),
    );
  },

  deleteBlock(id: string, source = 'ui'): Promise<ServerState> {
    return execEnvelope(makeEnvelope({ cmd: 'delete_block', id }, source, 'Delete block'));
  },

  insertBlockRef(
    blockId: string,
    position: { x: number; y: number },
    scale = 1.0,
    rotationRad = 0.0,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'insert_block_ref',
          block_id: blockId,
          layer_id: null,
          position,
          scale,
          rotation_rad: rotationRad,
        },
        source,
        `Insert block (${position.x.toFixed(0)},${position.y.toFixed(0)})`,
      ),
    );
  },

  setLayoutMode(mode: 'model' | 'paper', source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'set_layout_mode', mode }, source, `Layout → ${mode}`),
    );
  },

  setPaperLayout(
    layout: {
      scale_denom: number;
      viewport_center_mm: { x: number; y: number };
      show_border: boolean;
      show_title_block: boolean;
      drawn_by: string;
      drawing_no: string;
      revision: string;
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'set_paper_layout', layout }, source, `Scale 1:${layout.scale_denom}`),
    );
  },

  dwgStatus(): Promise<{
    available: boolean;
    dwg2dxf_path: string | null;
    dxf2dwg_path: string | null;
    license_note: string;
    message_id: string;
    message_en: string;
  }> {
    return invokeOrFetch('dwg_status', undefined, '/api/dwg/status');
  },

  exportFile(
    format: 'dxf' | 'svg' | 'pdf' | 'dwg',
    path: string,
  ): Promise<{ format: string; exported_path: string; bytes_written: number }> {
    return invokeOrFetch('export_file', { format, path }, '/api/export', {
      method: 'POST',
      body: JSON.stringify({ format, path }),
    });
  },

  importFile(path: string): Promise<{ format: string; state: ServerState }> {
    return invokeOrFetch('import_file', { path }, '/api/import', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },

  addSolidPrimitive(
    name: string,
    primitive: PrimitiveSpec,
    originMm: { x: number; y: number; z: number } = { x: 0, y: 0, z: 0 },
    color: [number, number, number, number] = [96, 146, 206, 255],
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_solid_primitive',
          name,
          primitive,
          origin_mm: originMm,
          color,
          depends_on: [],
        },
        source,
        `3D ${name}`,
      ),
    );
  },

  updateSolidPrimitive(
    id: string,
    primitive: PrimitiveSpec,
    originMm?: { x: number; y: number; z: number },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'update_solid_primitive',
          id,
          primitive,
          origin_mm: originMm ?? null,
        },
        source,
        `Update 3D ${primitive.shape}`,
      ),
    );
  },

  deleteFeature(id: string, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'delete_feature', id }, source, 'Delete 3D feature'),
    );
  },

  /** Zero-JSON binary mesh fetch (`DRFM` raw little-endian bytes, zero JSON/base64). */
  async getSceneMeshBinary(): Promise<ArrayBuffer> {
    if (isTauriRuntime()) {
      const res = await callTauri<ArrayBuffer | Uint8Array>('get_scene_mesh_binary');
      if (res instanceof ArrayBuffer) return res;
      if (res instanceof Uint8Array) {
        return res.buffer.slice(res.byteOffset, res.byteOffset + res.byteLength) as ArrayBuffer;
      }
      throw new Error('Unexpected binary mesh IPC response');
    }
    const resp = await fetch('/api/mesh-binary');
    if (!resp.ok) {
      throw new Error(`HTTP ${resp.status} fetching /api/mesh-binary`);
    }
    return resp.arrayBuffer();
  },

  pick3d(
    origin: [number, number, number],
    direction: [number, number, number],
  ): Promise<{ hit: PickHit | null }> {
    return invokeOrFetch('pick_3d_ray', { origin, direction }, '/api/pick3d', {
      method: 'POST',
      body: JSON.stringify({ origin, direction }),
    });
  },

  solveSketchDemo(mode: 'under' | 'fully' | 'over' | 'conflicting'): Promise<SolverDemoResponse> {
    return invokeOrFetch('solve_sketch_demo', { mode }, '/api/solver/check', {
      method: 'POST',
      body: JSON.stringify({ mode }),
    });
  },

  solveSketch(sketch: SketchData): Promise<SketchSolveReport> {
    return invokeOrFetch('solve_sketch_payload', { sketch }, '/api/sketch/solve', {
      method: 'POST',
      body: JSON.stringify(sketch),
    });
  },

  addSketchFeature(
    name: string,
    sketch: SketchData,
    dependsOn: string[] = [],
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_sketch_feature',
          name,
          sketch,
          depends_on: dependsOn,
        },
        source,
        `Sketch ${name}`,
      ),
    );
  },

  updateSketchFeature(id: string, sketch: SketchData, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'update_sketch_feature',
          id,
          sketch,
        },
        source,
        'Update sketch',
      ),
    );
  },

  addExtrudeFeature(
    opts: {
      name: string;
      sketch_node: string;
      loop_index?: number;
      depth_mm: number;
      op?: ExtrudeOp;
      target_solid?: string | null;
      color?: [number, number, number, number];
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_extrude_feature',
          name: opts.name,
          sketch_node: opts.sketch_node,
          loop_index: opts.loop_index ?? 0,
          depth_mm: opts.depth_mm,
          op: opts.op ?? 'pad',
          target_solid: opts.target_solid ?? null,
          color: opts.color ?? [88, 138, 206, 255],
        },
        source,
        `Extrude ${opts.name}`,
      ),
    );
  },

  updateExtrudeFeature(id: string, depthMm: number, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'update_extrude_feature',
          id,
          depth_mm: depthMm,
        },
        source,
        `Update extrude ${depthMm.toFixed(1)}mm`,
      ),
    );
  },

  addRevolveFeature(
    opts: {
      name: string;
      sketch_node: string;
      loop_index?: number;
      axis?: RevolveAxis;
      angle_rad?: number;
      color?: [number, number, number, number];
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_revolve_feature',
          name: opts.name,
          sketch_node: opts.sketch_node,
          loop_index: opts.loop_index ?? 0,
          axis: opts.axis ?? { axis_type: 'sketch_y' },
          angle_rad: opts.angle_rad ?? Math.PI * 2,
          color: opts.color ?? [72, 152, 186, 255],
        },
        source,
        `Revolve ${opts.name}`,
      ),
    );
  },

  addBooleanFeature(
    opts: {
      name: string;
      kind: BooleanKind;
      base_solid: string;
      tool_solid: string;
      color?: [number, number, number, number];
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_boolean_feature',
          name: opts.name,
          kind: opts.kind,
          base_solid: opts.base_solid,
          tool_solid: opts.tool_solid,
          color: opts.color ?? [96, 146, 204, 255],
        },
        source,
        `Boolean ${opts.kind}`,
      ),
    );
  },

  addEdgeModifyFeature(
    opts: {
      name: string;
      target_solid: string;
      target_edges?: TopoRef[];
      spec: EdgeModifySpec;
      color?: [number, number, number, number];
    },
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'add_edge_modify_feature',
          name: opts.name,
          target_solid: opts.target_solid,
          target_edges: opts.target_edges ?? [],
          spec: opts.spec,
          color: opts.color ?? [98, 142, 198, 255],
        },
        source,
        opts.name,
      ),
    );
  },

  deleteEntities(ids: string[], source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope({ cmd: 'delete_entities', ids }, source, `Delete ${ids.length} entities`),
    );
  },

  setEntityLayer(ids: string[], layerId: string, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'set_entity_layer', ids, layer_id: layerId },
        source,
        `Salin Gaya (${ids.length})`,
      ),
    );
  },

  cleanDrawing(
    removeDuplicates = true,
    purgeUnused = true,
    source = 'ui',
  ): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        {
          cmd: 'clean_drawing',
          remove_duplicates: removeDuplicates,
          purge_unused: purgeUnused,
        },
        source,
        'Pembersih Gambar',
      ),
    );
  },

  setFeatureSuppressed(id: string, suppressed: boolean, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'set_feature_suppressed', id, suppressed },
        source,
        suppressed ? 'Suppress fitur' : 'Unsuppress fitur',
      ),
    );
  },

  setDagRollback(index: number | null, source = 'ui'): Promise<ServerState> {
    return execEnvelope(
      makeEnvelope(
        { cmd: 'set_dag_rollback', index },
        source,
        index === null ? 'Rollback → Akhir' : `Rollback → #${index}`,
      ),
    );
  },
};
