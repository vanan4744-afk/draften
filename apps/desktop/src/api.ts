import type {
  DisplayUnit,
  PaperOrientation,
  PaperSize,
  ProjectionAngle,
  ServerState,
} from './types';

type TauriInvokeFn = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
type TauriDialogOpenFn = (opts?: {
  multiple?: boolean;
  directory?: boolean;
  filters?: Array<{ name: string; extensions: string[] }>;
}) => Promise<string | string[] | null>;
type TauriDialogSaveFn = (opts?: {
  defaultPath?: string;
  filters?: Array<{ name: string; extensions: string[] }>;
}) => Promise<string | null>;
type TauriListenFn = (
  event: string,
  handler: (event: { payload: string }) => void,
) => Promise<() => void>;

interface TauriGlobal {
  core?: { invoke?: TauriInvokeFn };
  dialog?: { open?: TauriDialogOpenFn; save?: TauriDialogSaveFn };
  event?: { listen?: TauriListenFn };
}

function getTauriGlobal(): TauriGlobal | null {
  const win = window as unknown as {
    __TAURI__?: TauriGlobal;
    __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn };
  };
  if (win.__TAURI__?.core?.invoke) return win.__TAURI__;
  if (win.__TAURI_INTERNALS__?.invoke) return { core: { invoke: win.__TAURI_INTERNALS__.invoke } };
  return null;
}

function getTauriInvoke(): TauriInvokeFn | null {
  return getTauriGlobal()?.core?.invoke ?? null;
}

export function isTauriRuntime(): boolean {
  return getTauriInvoke() !== null;
}

export async function openNativeFileDialog(
  filters: Array<{ name: string; extensions: string[] }>,
): Promise<string | null> {
  const fn = getTauriGlobal()?.dialog?.open;
  if (!fn) return null;
  const picked = await fn({ multiple: false, directory: false, filters });
  if (typeof picked === 'string' && picked.trim().length > 0) return picked;
  return null;
}

export async function saveNativeFileDialog(
  defaultPath: string,
  filters: Array<{ name: string; extensions: string[] }>,
): Promise<string | null> {
  const fn = getTauriGlobal()?.dialog?.save;
  if (!fn) return null;
  const picked = await fn({ defaultPath, filters });
  if (typeof picked === 'string' && picked.trim().length > 0) return picked;
  return null;
}

export async function listenNativeFileDrop(
  onDropPath: (path: string) => void,
): Promise<(() => void) | null> {
  const listen = getTauriGlobal()?.event?.listen;
  if (!listen) return null;
  return listen('draften://file-dropped', (evt) => {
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
  const invoke = getTauriInvoke();
  if (invoke) {
    return invoke<T>(tauriCmd, tauriArgs);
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
    const invoke = getTauriInvoke();
    if (invoke) {
      try {
        const res = await invoke<{ ok?: boolean }>('health_check');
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
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    try {
      return await invoke<string | null>('take_startup_notice');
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

  snapQuery(cursor: { x: number; y: number }, radiusMm: number) {
    return invokeOrFetch<{
      snap: { point: { x: number; y: number }; kind: string; entity_id?: string | null } | null;
    }>('snap_query', { cursor, radiusMm }, '/api/snap', {
      method: 'POST',
      body: JSON.stringify({ cursor, radius_mm: radiusMm }),
    });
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
};
