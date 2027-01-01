import type {
  DisplayUnit,
  PaperOrientation,
  PaperSize,
  ProjectionAngle,
  ServerState,
} from './types';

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

export const draftenApi = {
  async health(): Promise<boolean> {
    try {
      const res = await fetch('/api/health');
      return res.ok;
    } catch {
      return false;
    }
  },

  getState(): Promise<ServerState> {
    return requestJson<ServerState>('/api/state');
  },

  newDocument(title: string): Promise<ServerState> {
    return requestJson<ServerState>('/api/new', {
      method: 'POST',
      body: JSON.stringify({ title }),
    });
  },

  async addLine2D(
    x1: number,
    y1: number,
    x2: number,
    y2: number,
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope(
          {
            cmd: 'add_line2_d',
            start: { x: x1, y: y1 },
            end: { x: x2, y: y2 },
          },
          source,
          `Line (${x1.toFixed(1)},${y1.toFixed(1)})→(${x2.toFixed(1)},${y2.toFixed(1)})`,
        ),
      ),
    });
    return res.state;
  },

  async addCircle2D(
    cx: number,
    cy: number,
    radiusMm: number,
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope(
          {
            cmd: 'add_circle2_d',
            center: { x: cx, y: cy },
            radius_mm: radiusMm,
          },
          source,
          `Circle (${cx.toFixed(1)},${cy.toFixed(1)}) r=${radiusMm.toFixed(1)}`,
        ),
      ),
    });
    return res.state;
  },

  async deleteEntity(id: string): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'delete_entity', id }, 'ui', 'Delete entity')),
    });
    return res.state;
  },

  async setDisplayUnit(unit: DisplayUnit): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'set_display_unit', unit }, 'ui', `Unit → ${unit}`)),
    });
    return res.state;
  },

  async setPaper(size: PaperSize, orientation: PaperOrientation): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'set_paper', size, orientation }, 'ui', `Paper → ${size}`),
      ),
    });
    return res.state;
  },

  async setProjection(angle: ProjectionAngle): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'set_projection_angle', angle }, 'ui', `Projection → ${angle}`),
      ),
    });
    return res.state;
  },

  async undo(): Promise<{ undone: string; state: ServerState }> {
    return requestJson('/api/undo', { method: 'POST' });
  },

  async redo(): Promise<{ redone: string; state: ServerState }> {
    return requestJson('/api/redo', { method: 'POST' });
  },

  beginPreview(label: string, source = 'ai'): Promise<ServerState> {
    return requestJson<ServerState>('/api/preview/begin', {
      method: 'POST',
      body: JSON.stringify({ source, label }),
    });
  },

  acceptPreview(): Promise<{ accepted: number; state: ServerState }> {
    return requestJson('/api/preview/accept', { method: 'POST' });
  },

  cancelPreview(): Promise<ServerState> {
    return requestJson<ServerState>('/api/preview/cancel', { method: 'POST' });
  },

  saveDcore(path: string): Promise<{ saved_path: string; state: ServerState }> {
    return requestJson('/api/save', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },

  loadDrf(path: string): Promise<{
    migrated_from_version: number | null;
    read_only_newer_version: boolean;
    state: ServerState;
  }> {
    return requestJson('/api/load', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },

  async addEntity2D(kind: Record<string, unknown>, label: string, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'add_entity2_d', kind }, source, label)),
    });
    return res.state;
  },

  async moveEntity(id: string, dxMm: number, dyMm: number, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'move_entity', id, dx_mm: dxMm, dy_mm: dyMm }, source, `Move (${dxMm.toFixed(1)},${dyMm.toFixed(1)})`),
      ),
    });
    return res.state;
  },

  async copyEntity(sourceId: string, dxMm: number, dyMm: number, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'copy_entity', source_id: sourceId, dx_mm: dxMm, dy_mm: dyMm }, source, `Copy (${dxMm.toFixed(1)},${dyMm.toFixed(1)})`),
      ),
    });
    return res.state;
  },

  async rotateEntity(id: string, pivot: { x: number; y: number }, angleRad: number, source = 'ui'): Promise<ServerState> {
    const deg = (angleRad * 180) / Math.PI;
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'rotate_entity', id, pivot, angle_rad: angleRad }, source, `Rotate ${deg.toFixed(1)}°`),
      ),
    });
    return res.state;
  },

  async scaleEntity(id: string, pivot: { x: number; y: number }, factor: number, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'scale_entity', id, pivot, factor }, source, `Scale ×${factor.toFixed(2)}`),
      ),
    });
    return res.state;
  },

  async mirrorEntity(
    id: string,
    axisA: { x: number; y: number },
    axisB: { x: number; y: number },
    keepSource = true,
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'mirror_entity', id, axis_a: axisA, axis_b: axisB, keep_source: keepSource }, source, 'Mirror'),
      ),
    });
    return res.state;
  },

  async offsetEntity(
    sourceId: string,
    distanceMm: number,
    sidePoint: { x: number; y: number },
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'offset_entity', source_id: sourceId, distance_mm: distanceMm, side_point: sidePoint }, source, `Offset ${distanceMm.toFixed(1)}mm`),
      ),
    });
    return res.state;
  },

  async trimEntity(
    targetId: string,
    cutterId: string,
    clickPoint: { x: number; y: number },
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'trim_entity', target_id: targetId, cutter_id: cutterId, click_point: clickPoint }, source, 'Trim'),
      ),
    });
    return res.state;
  },

  async extendEntity(
    targetId: string,
    boundaryId: string,
    clickPoint: { x: number; y: number },
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'extend_entity', target_id: targetId, boundary_id: boundaryId, click_point: clickPoint }, source, 'Extend'),
      ),
    });
    return res.state;
  },

  async filletLines(idA: string, idB: string, radiusMm: number, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'fillet_lines', id_a: idA, id_b: idB, radius_mm: radiusMm }, source, `Fillet R=${radiusMm.toFixed(1)}`),
      ),
    });
    return res.state;
  },

  async chamferLines(
    idA: string,
    idB: string,
    distAMm: number,
    distBMm: number,
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'chamfer_lines', id_a: idA, id_b: idB, dist_a_mm: distAMm, dist_b_mm: distBMm }, source, `Chamfer ${distAMm.toFixed(1)}×${distBMm.toFixed(1)}`),
      ),
    });
    return res.state;
  },

  async snapQuery(cursor: { x: number; y: number }, radiusMm: number) {
    return requestJson<{ snap: { point: { x: number; y: number }; kind: string; entity_id?: string | null } | null }>(
      '/api/snap',
      {
        method: 'POST',
        body: JSON.stringify({ cursor, radius_mm: radiusMm }),
      },
    );
  },

  async createLayer(
    name: string,
    color: { r: number; g: number; b: number; a: number },
    lineweightMm = 0.25,
    linetype = 'continuous',
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'create_layer', name, color, lineweight_mm: lineweightMm, linetype }, source, `+ Layer ${name}`),
      ),
    });
    return res.state;
  },

  async updateLayer(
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
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope({ cmd: 'update_layer', id, ...patch }, source, 'Update layer'),
      ),
    });
    return res.state;
  },

  async deleteLayer(id: string, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'delete_layer', id }, source, 'Delete layer')),
    });
    return res.state;
  },

  async setActiveLayer(id: string, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'set_active_layer', id }, source, 'Switch layer')),
    });
    return res.state;
  },

  async defineBlock(
    block: {
      id: string;
      name: string;
      base_point: { x: number; y: number };
      entities: Record<string, unknown>[];
      description?: string;
    },
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'define_block', block }, source, `Block ${block.name}`)),
    });
    return res.state;
  },

  async deleteBlock(id: string, source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'delete_block', id }, source, 'Delete block')),
    });
    return res.state;
  },

  async insertBlockRef(
    blockId: string,
    position: { x: number; y: number },
    scale = 1.0,
    rotationRad = 0.0,
    source = 'ui',
  ): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(
        makeEnvelope(
          { cmd: 'insert_block_ref', block_id: blockId, layer_id: null, position, scale, rotation_rad: rotationRad },
          source,
          `Insert block (${position.x.toFixed(0)},${position.y.toFixed(0)})`,
        ),
      ),
    });
    return res.state;
  },

  async setLayoutMode(mode: 'model' | 'paper', source = 'ui'): Promise<ServerState> {
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'set_layout_mode', mode }, source, `Layout → ${mode}`)),
    });
    return res.state;
  },

  async setPaperLayout(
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
    const res = await requestJson<{ state: ServerState }>('/api/execute', {
      method: 'POST',
      body: JSON.stringify(makeEnvelope({ cmd: 'set_paper_layout', layout }, source, `Scale 1:${layout.scale_denom}`)),
    });
    return res.state;
  },

  dwgStatus(): Promise<{
    available: boolean;
    dwg2dxf_path: string | null;
    dxf2dwg_path: string | null;
    license_note: string;
    message_id: string;
    message_en: string;
  }> {
    return requestJson('/api/dwg/status');
  },

  exportFile(
    format: 'dxf' | 'svg' | 'pdf' | 'dwg',
    path: string,
  ): Promise<{ format: string; exported_path: string; bytes_written: number }> {
    return requestJson('/api/export', {
      method: 'POST',
      body: JSON.stringify({ format, path }),
    });
  },

  importFile(path: string): Promise<{ format: string; state: ServerState }> {
    return requestJson('/api/import', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },
};
