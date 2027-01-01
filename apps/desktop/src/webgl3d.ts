import type { ThemeTokens, ViewPreset } from './types';

export interface DecodedMeshPacket {
  version: number;
  vertexCount: number;
  triIndexCount: number;
  edgeIndexCount: number;
  meshCount: number;
  originOffsetMm: [number, number, number];
  positions: Float32Array;
  normals: Float32Array;
  colors: Uint8Array;
  faceIds: Uint32Array;
  triIndices: Uint32Array;
  edgeIndices: Uint32Array;
}

const DRFM_HEADER_BYTES = 48;

/**
 * Decode a raw zero-JSON little-endian `DRFM` binary mesh packet directly into TypedArrays.
 */
export function decodeDrfmPacket(buffer: ArrayBuffer): DecodedMeshPacket {
  if (buffer.byteLength < DRFM_HEADER_BYTES) {
    throw new Error(`DRFM header truncated (${buffer.byteLength} bytes)`);
  }
  const view = new DataView(buffer);
  const magic = String.fromCharCode(
    view.getUint8(0),
    view.getUint8(1),
    view.getUint8(2),
    view.getUint8(3),
  );
  if (magic !== 'DRFM') {
    throw new Error(`Invalid DRFM magic: ${magic}`);
  }
  const version = view.getUint32(4, true);
  if (version !== 1) {
    throw new Error(`Unsupported DRFM version: ${version}`);
  }
  const vertexCount = view.getUint32(8, true);
  const triIndexCount = view.getUint32(12, true);
  const edgeIndexCount = view.getUint32(16, true);
  const meshCount = view.getUint32(20, true);
  const ox = view.getFloat64(24, true);
  const oy = view.getFloat64(32, true);
  const oz = view.getFloat64(40, true);

  const expected =
    DRFM_HEADER_BYTES + vertexCount * 32 + triIndexCount * 4 + edgeIndexCount * 4;
  if (buffer.byteLength !== expected) {
    throw new Error(`DRFM length mismatch: expected ${expected}, got ${buffer.byteLength}`);
  }

  let off = DRFM_HEADER_BYTES;
  const positions = new Float32Array(buffer, off, vertexCount * 3);
  off += vertexCount * 12;
  const normals = new Float32Array(buffer, off, vertexCount * 3);
  off += vertexCount * 12;
  const colors = new Uint8Array(buffer, off, vertexCount * 4);
  off += vertexCount * 4;
  const faceIds = new Uint32Array(buffer, off, vertexCount);
  off += vertexCount * 4;
  const triIndices = new Uint32Array(buffer, off, triIndexCount);
  off += triIndexCount * 4;
  const edgeIndices = new Uint32Array(buffer, off, edgeIndexCount);

  return {
    version,
    vertexCount,
    triIndexCount,
    edgeIndexCount,
    meshCount,
    originOffsetMm: [ox, oy, oz],
    positions,
    normals,
    colors,
    faceIds,
    triIndices,
    edgeIndices,
  };
}

interface Vec3 {
  x: number;
  y: number;
  z: number;
}

function sub3(a: Vec3, b: Vec3): Vec3 {
  return { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z };
}

function cross3(a: Vec3, b: Vec3): Vec3 {
  return {
    x: a.y * b.z - a.z * b.y,
    y: a.z * b.x - a.x * b.z,
    z: a.x * b.y - a.y * b.x,
  };
}

function dot3(a: Vec3, b: Vec3): number {
  return a.x * b.x + a.y * b.y + a.z * b.z;
}

function norm3(v: Vec3): Vec3 {
  const len = Math.hypot(v.x, v.y, v.z) || 1;
  return { x: v.x / len, y: v.y / len, z: v.z / len };
}

function hexToRgb01(hex: string): [number, number, number] {
  const clean = hex.trim().replace('#', '');
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16);
    const g = parseInt(clean[1] + clean[1], 16);
    const b = parseInt(clean[2] + clean[2], 16);
    return [r / 255, g / 255, b / 255];
  }
  const n = parseInt(clean.slice(0, 6), 16);
  if (!Number.isFinite(n)) return [0.5, 0.5, 0.5];
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

function mat4Mul(a: Float32Array, b: Float32Array): Float32Array {
  const out = new Float32Array(16);
  for (let col = 0; col < 4; col += 1) {
    for (let row = 0; row < 4; row += 1) {
      out[col * 4 + row] =
        a[0 * 4 + row] * b[col * 4 + 0] +
        a[1 * 4 + row] * b[col * 4 + 1] +
        a[2 * 4 + row] * b[col * 4 + 2] +
        a[3 * 4 + row] * b[col * 4 + 3];
    }
  }
  return out;
}

function mat4Perspective(fovRad: number, aspect: number, near: number, far: number): Float32Array {
  const f = 1 / Math.tan(fovRad * 0.5);
  const nf = 1 / (near - far);
  const m = new Float32Array(16);
  m[0] = f / Math.max(aspect, 0.1);
  m[5] = f;
  m[10] = (far + near) * nf;
  m[11] = -1;
  m[14] = 2 * far * near * nf;
  return m;
}

function mat4LookAt(eye: Vec3, target: Vec3, up: Vec3): Float32Array {
  const f = norm3(sub3(target, eye));
  const s = norm3(cross3(f, up));
  const u = cross3(s, f);
  const m = new Float32Array(16);
  m[0] = s.x;
  m[1] = u.x;
  m[2] = -f.x;
  m[4] = s.y;
  m[5] = u.y;
  m[6] = -f.y;
  m[8] = s.z;
  m[9] = u.z;
  m[10] = -f.z;
  m[12] = -dot3(s, eye);
  m[13] = -dot3(u, eye);
  m[14] = dot3(f, eye);
  m[15] = 1;
  return m;
}

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const sh = gl.createShader(type);
  if (!sh) throw new Error('WebGL2 shader creation failed');
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const info = gl.getShaderInfoLog(sh) || 'unknown shader error';
    gl.deleteShader(sh);
    throw new Error(info);
  }
  return sh;
}

function linkProgram(gl: WebGL2RenderingContext, vsSrc: string, fsSrc: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc);
  const prog = gl.createProgram();
  if (!prog) throw new Error('WebGL2 program creation failed');
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const info = gl.getProgramInfoLog(prog) || 'unknown link error';
    gl.deleteProgram(prog);
    throw new Error(info);
  }
  return prog;
}

const MESH_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;

uniform mat4 u_view_proj;

out vec3 v_world_pos;
out vec3 v_normal;
out vec4 v_color;

void main() {
  gl_Position = u_view_proj * vec4(a_pos, 1.0);
  v_world_pos = a_pos;
  v_normal = normalize(a_normal);
  v_color = a_color;
}
`;

const MESH_FS = `#version 300 es
precision highp float;
in vec3 v_world_pos;
in vec3 v_normal;
in vec4 v_color;

uniform vec3 u_light_dir;
uniform vec3 u_eye_pos;
uniform vec3 u_edge_tint;
uniform int u_is_highlight;

out vec4 frag_color;

void main() {
  vec3 n = normalize(v_normal);
  vec3 l = normalize(u_light_dir);
  vec3 v = normalize(u_eye_pos - v_world_pos);
  vec3 h = normalize(l + v);

  float ndl = max(dot(n, l), 0.0);
  float hemi = n.z * 0.5 + 0.5;
  vec3 ambient = mix(vec3(0.24, 0.27, 0.33), vec3(0.56, 0.61, 0.69), hemi);
  float spec = pow(max(dot(n, h), 0.0), 32.0) * 0.24;
  float rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.14;
  vec3 base = v_color.rgb;
  if (u_is_highlight == 1) {
    base = mix(base, u_edge_tint, 0.35);
  }
  vec3 lit = base * (ambient + ndl * 0.68) + vec3(spec + rim);
  frag_color = vec4(min(lit, vec3(1.0)), v_color.a);
}
`;

const LINE_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_color;
uniform mat4 u_view_proj;
out vec4 v_color;
void main() {
  gl_Position = u_view_proj * vec4(a_pos, 1.0);
  v_color = a_color;
}
`;

const LINE_FS = `#version 300 es
precision highp float;
in vec4 v_color;
out vec4 frag_color;
void main() {
  frag_color = v_color;
}
`;

export interface OrbitCamera {
  yaw: number;
  pitch: number;
  distance: number;
  target: Vec3;
}

export class Viewport3D {
  readonly canvas: HTMLCanvasElement;
  readonly backendName: 'WebGL2 3D' | 'Canvas 2D Fallback';
  private gl: WebGL2RenderingContext | null = null;
  private ctx2d: CanvasRenderingContext2D | null = null;
  private meshProg: WebGLProgram | null = null;
  private lineProg: WebGLProgram | null = null;
  private meshVao: WebGLVertexArrayObject | null = null;
  private posBuf: WebGLBuffer | null = null;
  private normBuf: WebGLBuffer | null = null;
  private colBuf: WebGLBuffer | null = null;
  private triIdxBuf: WebGLBuffer | null = null;
  private edgeIdxBuf: WebGLBuffer | null = null;
  private gridVao: WebGLVertexArrayObject | null = null;
  private gridPosBuf: WebGLBuffer | null = null;
  private gridColBuf: WebGLBuffer | null = null;
  private gridVertexCount = 0;

  private packet: DecodedMeshPacket | null = null;
  private camera: OrbitCamera = {
    yaw: Math.PI * 0.25,
    pitch: 0.54,
    distance: 165,
    target: { x: 0, y: 0, z: 12 },
  };
  private width = 800;
  private height = 500;
  private theme: ThemeTokens;
  private lastByteLen = 0;
  private pickedFaceId: number | null = null;

  constructor(canvas: HTMLCanvasElement, theme: ThemeTokens) {
    this.canvas = canvas;
    this.theme = theme;
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: false });
    if (gl) {
      this.gl = gl;
      this.backendName = 'WebGL2 3D';
      this.initGl(gl);
    } else {
      this.ctx2d = canvas.getContext('2d');
      this.backendName = 'Canvas 2D Fallback';
    }
  }

  private initGl(gl: WebGL2RenderingContext) {
    this.meshProg = linkProgram(gl, MESH_VS, MESH_FS);
    this.lineProg = linkProgram(gl, LINE_VS, LINE_FS);

    this.meshVao = gl.createVertexArray();
    this.posBuf = gl.createBuffer();
    this.normBuf = gl.createBuffer();
    this.colBuf = gl.createBuffer();
    this.triIdxBuf = gl.createBuffer();
    this.edgeIdxBuf = gl.createBuffer();

    this.gridVao = gl.createVertexArray();
    this.gridPosBuf = gl.createBuffer();
    this.gridColBuf = gl.createBuffer();

    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    this.rebuildGridBuffers();
  }

  setTheme(theme: ThemeTokens) {
    this.theme = theme;
    if (this.gl) {
      this.rebuildGridBuffers();
    }
    this.render();
  }

  setPreset(preset: ViewPreset) {
    switch (preset) {
      case 'iso':
        this.camera.yaw = Math.PI * 0.25;
        this.camera.pitch = 0.56;
        break;
      case 'top':
        this.camera.yaw = 0;
        this.camera.pitch = 1.54;
        break;
      case 'front':
        this.camera.yaw = -Math.PI * 0.5;
        this.camera.pitch = 0.02;
        break;
      case 'right':
        this.camera.yaw = 0;
        this.camera.pitch = 0.02;
        break;
    }
    this.render();
  }

  orbit(deltaYaw: number, deltaPitch: number) {
    this.camera.yaw += deltaYaw;
    this.camera.pitch = Math.max(-1.52, Math.min(1.54, this.camera.pitch + deltaPitch));
    this.render();
  }

  zoom(factor: number) {
    this.camera.distance = Math.max(18, Math.min(800, this.camera.distance * factor));
    this.render();
  }

  panScreen(dxPx: number, dyPx: number) {
    const { eye, right, up } = this.computeCameraFrame();
    const dist = Math.hypot(
      eye.x - this.camera.target.x,
      eye.y - this.camera.target.y,
      eye.z - this.camera.target.z,
    );
    const scale = dist * 0.0018;
    this.camera.target.x += (-right.x * dxPx + up.x * dyPx) * scale;
    this.camera.target.y += (-right.y * dxPx + up.y * dyPx) * scale;
    this.camera.target.z += (-right.z * dxPx + up.z * dyPx) * scale;
    this.render();
  }

  setPickedFaceId(faceId: number | null) {
    this.pickedFaceId = faceId;
    this.render();
  }

  getCamera(): OrbitCamera {
    return {
      ...this.camera,
      target: { ...this.camera.target },
    };
  }

  getLastByteLength(): number {
    return this.lastByteLen;
  }

  getMeshSummary(): { meshes: number; triangles: number; vertices: number; bytes: number } {
    if (!this.packet) {
      return { meshes: 0, triangles: 0, vertices: 0, bytes: this.lastByteLen };
    }
    return {
      meshes: this.packet.meshCount,
      triangles: Math.floor(this.packet.triIndexCount / 3),
      vertices: this.packet.vertexCount,
      bytes: this.lastByteLen,
    };
  }

  resize(width: number, height: number, dpr = window.devicePixelRatio || 1) {
    this.width = Math.max(100, width);
    this.height = Math.max(100, height);
    this.canvas.width = Math.round(this.width * dpr);
    this.canvas.height = Math.round(this.height * dpr);
    this.canvas.style.width = `${this.width}px`;
    this.canvas.style.height = `${this.height}px`;
    if (this.gl) {
      this.gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    }
    this.render();
  }

  updateBinaryMesh(buffer: ArrayBuffer) {
    this.lastByteLen = buffer.byteLength;
    this.packet = decodeDrfmPacket(buffer);
    if (this.gl) {
      this.uploadPacketToGl(this.gl, this.packet);
    }
    this.render();
  }

  private uploadPacketToGl(gl: WebGL2RenderingContext, pkt: DecodedMeshPacket) {
    gl.bindVertexArray(this.meshVao);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.posBuf);
    gl.bufferData(gl.ARRAY_BUFFER, pkt.positions, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.normBuf);
    gl.bufferData(gl.ARRAY_BUFFER, pkt.normals, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.colBuf);
    gl.bufferData(gl.ARRAY_BUFFER, pkt.colors, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, 0, 0);

    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.triIdxBuf);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, pkt.triIndices, gl.DYNAMIC_DRAW);

    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.edgeIdxBuf);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, pkt.edgeIndices, gl.DYNAMIC_DRAW);

    gl.bindVertexArray(null);
  }

  private rebuildGridBuffers() {
    const gl = this.gl;
    if (!gl) return;
    const minorRgb = hexToRgb01(this.theme.gridMinor);
    const majorRgb = hexToRgb01(this.theme.gridMajor);
    const axX = hexToRgb01(this.theme.axisX);
    const axY = hexToRgb01(this.theme.axisY);
    const axZ = hexToRgb01(this.theme.axisZ);

    const pos: number[] = [];
    const col: number[] = [];
    const pushLine = (
      x0: number,
      y0: number,
      z0: number,
      x1: number,
      y1: number,
      z1: number,
      c: [number, number, number],
      a0: number,
      a1: number,
    ) => {
      pos.push(x0, y0, z0, x1, y1, z1);
      col.push(c[0], c[1], c[2], a0, c[0], c[1], c[2], a1);
    };

    const extent = 120;
    const step = 10;
    const rings = 4;
    for (let i = -extent; i <= extent; i += step) {
      if (i === 0) continue;
      const isMajor = i % 50 === 0;
      const c = isMajor ? majorRgb : minorRgb;
      const baseAlpha = isMajor ? 0.65 : 0.38;
      // Split grid line into segments for smooth radial fade
      const seg = extent / rings;
      for (let r = -rings; r < rings; r += 1) {
        const t0 = r * seg;
        const t1 = (r + 1) * seg;
        const f0 = Math.max(0, 1 - Math.hypot(i, t0) / (extent * 1.15));
        const f1 = Math.max(0, 1 - Math.hypot(i, t1) / (extent * 1.15));
        pushLine(i, t0, 0, i, t1, 0, c, baseAlpha * f0, baseAlpha * f1);
        pushLine(t0, i, 0, t1, i, 0, c, baseAlpha * f0, baseAlpha * f1);
      }
    }
    // Standard CAD X / Y / Z axes crossing (0,0,0)
    pushLine(-extent, 0, 0.02, extent, 0, 0.02, axX, 0.15, 0.92);
    pushLine(0, -extent, 0.02, 0, extent, 0.02, axY, 0.15, 0.92);
    pushLine(0, 0, 0, 0, 0, 75, axZ, 0.95, 0.45);

    this.gridVertexCount = pos.length / 3;
    gl.bindVertexArray(this.gridVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.gridPosBuf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(pos), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.gridColBuf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(col), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
  }

  private computeCameraFrame() {
    const cp = Math.cos(this.camera.pitch);
    const sp = Math.sin(this.camera.pitch);
    const cy = Math.cos(this.camera.yaw);
    const sy = Math.sin(this.camera.yaw);
    const eye: Vec3 = {
      x: this.camera.target.x + this.camera.distance * cp * cy,
      y: this.camera.target.y + this.camera.distance * cp * sy,
      z: this.camera.target.z + this.camera.distance * sp,
    };
    const forward = norm3(sub3(this.camera.target, eye));
    const worldUp: Vec3 = { x: 0, y: 0, z: 1 };
    const right = norm3(cross3(forward, worldUp));
    const up = cross3(right, forward);
    return { eye, forward, right, up };
  }

  /**
   * Compute world/RTE pick ray `(origin, direction)` passing through viewport pixel `(px, py)`.
   */
  computePickRay(px: number, py: number): { origin: [number, number, number]; direction: [number, number, number] } {
    const { eye, forward, right, up } = this.computeCameraFrame();
    const fovRad = (42 * Math.PI) / 180;
    const aspect = this.width / Math.max(this.height, 1);
    const tanHalf = Math.tan(fovRad * 0.5);
    const ndcX = (px / this.width) * 2 - 1;
    const ndcY = 1 - (py / this.height) * 2;
    const dir = norm3({
      x: forward.x + right.x * (ndcX * aspect * tanHalf) + up.x * (ndcY * tanHalf),
      y: forward.y + right.y * (ndcX * aspect * tanHalf) + up.y * (ndcY * tanHalf),
      z: forward.z + right.z * (ndcX * aspect * tanHalf) + up.z * (ndcY * tanHalf),
    });
    return {
      origin: [eye.x, eye.y, eye.z],
      direction: [dir.x, dir.y, dir.z],
    };
  }

  render() {
    if (this.gl) {
      this.renderGl(this.gl);
    } else if (this.ctx2d) {
      this.renderFallback2d(this.ctx2d);
    }
  }

  private renderGl(gl: WebGL2RenderingContext) {
    const bg = hexToRgb01(this.theme.canvas);
    gl.clearColor(bg[0], bg[1], bg[2], 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const { eye } = this.computeCameraFrame();
    const proj = mat4Perspective((42 * Math.PI) / 180, this.width / Math.max(this.height, 1), 0.5, 2500);
    const view = mat4LookAt(eye, this.camera.target, { x: 0, y: 0, z: 1 });
    const vp = mat4Mul(proj, view);

    // 1. Adaptive radial-faded grid + RGB axes
    if (this.lineProg && this.gridVao && this.gridVertexCount > 0) {
      gl.useProgram(this.lineProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.lineProg, 'u_view_proj'), false, vp);
      gl.bindVertexArray(this.gridVao);
      gl.drawArrays(gl.LINES, 0, this.gridVertexCount);
      gl.bindVertexArray(null);
    }

    // 2. Shaded solid triangles from DRFM binary buffers
    if (this.packet && this.packet.triIndexCount > 0 && this.meshProg && this.meshVao) {
      gl.useProgram(this.meshProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.meshProg, 'u_view_proj'), false, vp);
      gl.uniform3f(gl.getUniformLocation(this.meshProg, 'u_light_dir'), 0.45, -0.35, 0.82);
      gl.uniform3f(gl.getUniformLocation(this.meshProg, 'u_eye_pos'), eye.x, eye.y, eye.z);
      const hi = hexToRgb01(this.theme.highlight);
      gl.uniform3f(gl.getUniformLocation(this.meshProg, 'u_edge_tint'), hi[0], hi[1], hi[2]);
      gl.uniform1i(
        gl.getUniformLocation(this.meshProg, 'u_is_highlight'),
        this.pickedFaceId !== null ? 1 : 0,
      );

      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.0, 1.0);
      gl.bindVertexArray(this.meshVao);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.triIdxBuf);
      gl.drawElements(gl.TRIANGLES, this.packet.triIndexCount, gl.UNSIGNED_INT, 0);
      gl.disable(gl.POLYGON_OFFSET_FILL);

      // 3. Sharp feature edge highlight overlay
      if (this.packet.edgeIndexCount > 0 && this.lineProg) {
        gl.useProgram(this.lineProg);
        gl.uniformMatrix4fv(gl.getUniformLocation(this.lineProg, 'u_view_proj'), false, vp);
        gl.disableVertexAttribArray(2);
        gl.disableVertexAttribArray(1);
        gl.vertexAttrib4f(1, 0.08, 0.12, 0.18, 0.72);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.edgeIdxBuf);
        gl.drawElements(gl.LINES, this.packet.edgeIndexCount, gl.UNSIGNED_INT, 0);
        gl.enableVertexAttribArray(1);
        gl.enableVertexAttribArray(2);
      }
      gl.bindVertexArray(null);
    }
  }

  private renderFallback2d(ctx: CanvasRenderingContext2D) {
    const dpr = window.devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = this.theme.canvas;
    ctx.fillRect(0, 0, this.width, this.height);

    const { eye, forward, right, up } = this.computeCameraFrame();
    const fovScale = this.height * 0.9;
    const proj = (x: number, y: number, z: number): [number, number] | null => {
      const dx = x - eye.x;
      const dy = y - eye.y;
      const dz = z - eye.z;
      const depth = dx * forward.x + dy * forward.y + dz * forward.z;
      if (depth <= 1) return null;
      const rx = dx * right.x + dy * right.y + dz * right.z;
      const uy = dx * up.x + dy * up.y + dz * up.z;
      return [this.width * 0.5 + (rx / depth) * fovScale, this.height * 0.5 - (uy / depth) * fovScale];
    };

    ctx.strokeStyle = this.theme.gridMajor;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let i = -80; i <= 80; i += 20) {
      const a = proj(i, -80, 0);
      const b = proj(i, 80, 0);
      const c = proj(-80, i, 0);
      const d = proj(80, i, 0);
      if (a && b) {
        ctx.moveTo(a[0], a[1]);
        ctx.lineTo(b[0], b[1]);
      }
      if (c && d) {
        ctx.moveTo(c[0], c[1]);
        ctx.lineTo(d[0], d[1]);
      }
    }
    ctx.stroke();

    if (this.packet && this.packet.edgeIndexCount > 0) {
      ctx.strokeStyle = this.theme.highlight;
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      for (let i = 0; i < this.packet.edgeIndexCount; i += 2) {
        const i0 = this.packet.edgeIndices[i] * 3;
        const i1 = this.packet.edgeIndices[i + 1] * 3;
        const p0 = proj(this.packet.positions[i0], this.packet.positions[i0 + 1], this.packet.positions[i0 + 2]);
        const p1 = proj(this.packet.positions[i1], this.packet.positions[i1 + 1], this.packet.positions[i1 + 2]);
        if (p0 && p1) {
          ctx.moveTo(p0[0], p0[1]);
          ctx.lineTo(p1[0], p1[1]);
        }
      }
      ctx.stroke();
    }
  }
}
