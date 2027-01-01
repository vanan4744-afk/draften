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

  loadDcore(path: string): Promise<{
    migrated_from_version: number | null;
    read_only_newer_version: boolean;
    state: ServerState;
  }> {
    return requestJson('/api/load', {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },
};
