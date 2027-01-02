import type { Projection3DMode, ThemeTokens, ViewPreset } from './types';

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
const FOV_DEG = 42;
const FOV_RAD = (FOV_DEG * Math.PI) / 180;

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

interface Bounds3 {
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
  minZ: number;
  maxZ: number;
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

function luminance01(rgb: [number, number, number]): number {
  return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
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

function mat4Ortho(halfWidth: number, halfHeight: number, near: number, far: number): Float32Array {
  const hw = Math.max(halfWidth, 0.05);
  const hh = Math.max(halfHeight, 0.05);
  const m = new Float32Array(16);
  m[0] = 1 / hw;
  m[5] = 1 / hh;
  m[10] = -2 / (far - near);
  m[14] = -(far + near) / (far - near);
  m[15] = 1;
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

function presetAngles(preset: ViewPreset): { yaw: number; pitch: number } {
  switch (preset) {
    case 'top':
      return { yaw: 0, pitch: 1.54 };
    case 'front':
      return { yaw: -Math.PI * 0.5, pitch: 0.02 };
    case 'right':
      return { yaw: 0, pitch: 0.02 };
    case 'iso':
    default:
      return { yaw: Math.PI * 0.25, pitch: 0.56 };
  }
}

const MESH_VS = `#version 300 es
precision highp float;
precision highp int;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;
layout(location = 3) in uint a_face_id;

uniform mat4 u_view_proj;

out vec3 v_world_pos;
out vec3 v_normal;
out vec4 v_color;
flat out uint v_face_id;

void main() {
  gl_Position = u_view_proj * vec4(a_pos, 1.0);
  v_world_pos = a_pos;
  v_normal = normalize(a_normal);
  v_color = a_color;
  v_face_id = a_face_id;
}
`;

/**
 * 3-point studio lighting (Key + cool Fill + grazing Rim) + per-face TopoRef highlight.
 */
const MESH_FS = `#version 300 es
precision highp float;
precision highp int;
in vec3 v_world_pos;
in vec3 v_normal;
in vec4 v_color;
flat in uint v_face_id;

uniform vec3 u_eye_pos;
uniform vec3 u_highlight_color;
uniform int u_is_ortho;
uniform vec3 u_view_forward;
uniform int u_has_picked_face;
uniform uint u_picked_face_id;
uniform int u_has_hover_face;
uniform uint u_hover_face_id;

out vec4 frag_color;

void main() {
  vec3 n = normalize(v_normal);
  vec3 v = u_is_ortho == 1 ? normalize(-u_view_forward) : normalize(u_eye_pos - v_world_pos);

  // 3-Point Studio Lighting Rig (Z-up)
  vec3 l_key  = normalize(vec3(0.46, -0.44, 0.77));
  vec3 l_fill = normalize(vec3(-0.72, 0.42, 0.55));
  vec3 l_rim  = normalize(vec3(-0.22, 0.84, -0.49));

  float ndl_key  = max(dot(n, l_key), 0.0);
  float ndl_fill = max(dot(n, l_fill), 0.0);
  float ndl_rim  = max(dot(n, l_rim), 0.0);

  vec3 h_key = normalize(l_key + v);
  float spec_key = pow(max(dot(n, h_key), 0.0), 44.0) * 0.27;
  float fresnel_rim = pow(1.0 - max(dot(n, v), 0.0), 3.1) * 0.15;

  float hemi = n.z * 0.5 + 0.5;
  vec3 hemi_amb = mix(vec3(0.21, 0.24, 0.29), vec3(0.44, 0.48, 0.55), hemi);

  vec3 base = v_color.rgb;
  float boost = 0.0;
  if (u_has_picked_face == 1 && v_face_id == u_picked_face_id) {
    base = mix(base, u_highlight_color, 0.52);
    boost = 0.12;
  } else if (u_has_hover_face == 1 && v_face_id == u_hover_face_id) {
    base = mix(base, u_highlight_color, 0.30);
    boost = 0.06;
  }

  vec3 studio_diff =
    hemi_amb +
    vec3(1.00, 0.98, 0.95) * (ndl_key * 0.62) +
    vec3(0.82, 0.90, 1.00) * (ndl_fill * 0.26) +
    vec3(0.92, 0.95, 1.00) * (ndl_rim * 0.16);

  vec3 lit = base * studio_diff + vec3(spec_key + fresnel_rim + boost);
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

const SHADOW_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_uv;
uniform mat4 u_view_proj;
uniform vec2 u_center;
uniform vec2 u_radii;
uniform float u_z;
out vec2 v_uv;
void main() {
  v_uv = a_uv;
  vec3 world = vec3(u_center.x + a_uv.x * u_radii.x, u_center.y + a_uv.y * u_radii.y, u_z);
  gl_Position = u_view_proj * vec4(world, 1.0);
}
`;

const SHADOW_FS = `#version 300 es
precision highp float;
in vec2 v_uv;
uniform float u_max_alpha;
out vec4 frag_color;
void main() {
  float r2 = dot(v_uv, v_uv);
  if (r2 > 1.0) discard;
  float falloff = exp(-2.9 * r2) * smoothstep(1.0, 0.12, r2);
  frag_color = vec4(0.05, 0.07, 0.11, u_max_alpha * falloff);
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
  private shadowProg: WebGLProgram | null = null;
  private meshVao: WebGLVertexArrayObject | null = null;
  private posBuf: WebGLBuffer | null = null;
  private normBuf: WebGLBuffer | null = null;
  private colBuf: WebGLBuffer | null = null;
  private faceIdBuf: WebGLBuffer | null = null;
  private triIdxBuf: WebGLBuffer | null = null;
  private edgeIdxBuf: WebGLBuffer | null = null;
  private gridVao: WebGLVertexArrayObject | null = null;
  private gridPosBuf: WebGLBuffer | null = null;
  private gridColBuf: WebGLBuffer | null = null;
  private gridVertexCount = 0;
  private shadowVao: WebGLVertexArrayObject | null = null;
  private shadowBuf: WebGLBuffer | null = null;

  private packet: DecodedMeshPacket | null = null;
  private packetBounds: Bounds3 | null = null;
  private projectionMode: Projection3DMode = 'perspective';
  private camera: OrbitCamera = {
    yaw: Math.PI * 0.25,
    pitch: 0.56,
    distance: 165,
    target: { x: 0, y: 0, z: 12 },
  };
  private animRaf: number | null = null;
  private width = 800;
  private height = 500;
  private theme: ThemeTokens;
  private lastByteLen = 0;
  private pickedFaceId: number | null = null;
  private hoveredFaceId: number | null = null;
  private showGrid = true;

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
    this.shadowProg = linkProgram(gl, SHADOW_VS, SHADOW_FS);

    this.meshVao = gl.createVertexArray();
    this.posBuf = gl.createBuffer();
    this.normBuf = gl.createBuffer();
    this.colBuf = gl.createBuffer();
    this.faceIdBuf = gl.createBuffer();
    this.triIdxBuf = gl.createBuffer();
    this.edgeIdxBuf = gl.createBuffer();

    this.gridVao = gl.createVertexArray();
    this.gridPosBuf = gl.createBuffer();
    this.gridColBuf = gl.createBuffer();

    this.shadowVao = gl.createVertexArray();
    this.shadowBuf = gl.createBuffer();
    gl.bindVertexArray(this.shadowVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.shadowBuf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, 1, 1, -1, -1, 1, 1, -1, 1]),
      gl.STATIC_DRAW,
    );
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);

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

  setShowGrid(show: boolean) {
    this.showGrid = show;
    this.render();
  }

  getProjectionMode(): Projection3DMode {
    return this.projectionMode;
  }

  setProjectionMode(mode: Projection3DMode) {
    this.projectionMode = mode;
    this.render();
  }

  toggleProjectionMode(): Projection3DMode {
    this.projectionMode = this.projectionMode === 'perspective' ? 'orthographic' : 'perspective';
    this.render();
    return this.projectionMode;
  }

  private stopCameraAnim() {
    if (this.animRaf !== null) {
      cancelAnimationFrame(this.animRaf);
      this.animRaf = null;
    }
  }

  setPreset(preset: ViewPreset) {
    this.stopCameraAnim();
    const target = presetAngles(preset);
    this.camera.yaw = target.yaw;
    this.camera.pitch = target.pitch;
    this.render();
  }

  /**
   * Smooth ~250 ms cubic ease-out ViewCube camera transition.
   */
  animateToPreset(preset: ViewPreset, durationMs = 250) {
    this.stopCameraAnim();
    const goal = presetAngles(preset);
    const startYaw = this.camera.yaw;
    const startPitch = this.camera.pitch;
    let deltaYaw = (goal.yaw - startYaw) % (Math.PI * 2);
    if (deltaYaw > Math.PI) deltaYaw -= Math.PI * 2;
    if (deltaYaw < -Math.PI) deltaYaw += Math.PI * 2;
    const deltaPitch = goal.pitch - startPitch;

    if (durationMs <= 0 || (Math.abs(deltaYaw) < 1e-4 && Math.abs(deltaPitch) < 1e-4)) {
      this.camera.yaw = goal.yaw;
      this.camera.pitch = goal.pitch;
      this.render();
      return;
    }

    const t0 = performance.now();
    const step = (now: number) => {
      const elapsed = now - t0;
      const u = Math.max(0, Math.min(1, elapsed / durationMs));
      const ease = 1 - Math.pow(1 - u, 3);
      this.camera.yaw = startYaw + deltaYaw * ease;
      this.camera.pitch = startPitch + deltaPitch * ease;
      this.render();
      if (u < 1) {
        this.animRaf = requestAnimationFrame(step);
      } else {
        this.animRaf = null;
      }
    };
    this.animRaf = requestAnimationFrame(step);
  }

  orbit(deltaYaw: number, deltaPitch: number) {
    this.stopCameraAnim();
    this.camera.yaw += deltaYaw;
    this.camera.pitch = Math.max(-1.52, Math.min(1.54, this.camera.pitch + deltaPitch));
    this.render();
  }

  zoom(factor: number) {
    this.camera.distance = Math.max(4, Math.min(4000, this.camera.distance * factor));
    this.render();
  }

  zoomDeltaY(deltaY: number) {
    const clamped = Math.max(-240, Math.min(240, deltaY));
    const factor = Math.exp(clamped * 0.0016);
    this.zoom(factor);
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
    if (this.pickedFaceId === faceId) return;
    this.pickedFaceId = faceId;
    this.render();
  }

  setHoveredFaceId(faceId: number | null) {
    if (this.hoveredFaceId === faceId) return;
    this.hoveredFaceId = faceId;
    this.render();
  }

  getHoveredFaceId(): number | null {
    return this.hoveredFaceId;
  }

  getPickedFaceId(): number | null {
    return this.pickedFaceId;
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
    this.packetBounds = this.computePacketBounds(this.packet);
    if (this.gl) {
      this.uploadPacketToGl(this.gl, this.packet);
    }
    this.render();
  }

  private computePacketBounds(pkt: DecodedMeshPacket): Bounds3 | null {
    if (pkt.vertexCount === 0) return null;
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    let minZ = Infinity;
    let maxZ = -Infinity;
    const p = pkt.positions;
    for (let i = 0; i < pkt.vertexCount * 3; i += 3) {
      const x = p[i];
      const y = p[i + 1];
      const z = p[i + 2];
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
      if (z < minZ) minZ = z;
      if (z > maxZ) maxZ = z;
    }
    if (!Number.isFinite(minX)) return null;
    return { minX, maxX, minY, maxY, minZ, maxZ };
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

    gl.bindBuffer(gl.ARRAY_BUFFER, this.faceIdBuf);
    gl.bufferData(gl.ARRAY_BUFFER, pkt.faceIds, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(3);
    gl.vertexAttribIPointer(3, 1, gl.UNSIGNED_INT, 0, 0);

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

    const extent = 160;
    const step = 10;
    const rings = 8;
    const fadeRadius = extent * 1.08;
    const radialFade = (x: number, y: number): number => {
      const u = Math.min(1, Math.hypot(x, y) / fadeRadius);
      // Smooth hermite distance fade to zero at perimeter
      const s = 1 - u;
      return s * s * (3 - 2 * s);
    };

    for (let i = -extent; i <= extent; i += step) {
      if (i === 0) continue;
      const isMajor = i % 50 === 0;
      const c = isMajor ? majorRgb : minorRgb;
      const baseAlpha = isMajor ? 0.68 : 0.36;
      const seg = extent / rings;
      for (let r = -rings; r < rings; r += 1) {
        const t0 = r * seg;
        const t1 = (r + 1) * seg;
        const f0 = radialFade(i, t0);
        const f1 = radialFade(i, t1);
        if (f0 <= 0.002 && f1 <= 0.002) continue;
        pushLine(i, t0, 0, i, t1, 0, c, baseAlpha * f0, baseAlpha * f1);
        pushLine(t0, i, 0, t1, i, 0, c, baseAlpha * f0, baseAlpha * f1);
      }
    }
    // Radial-faded X / Y / Z studio axes
    const segAx = extent / rings;
    for (let r = -rings; r < rings; r += 1) {
      const t0 = r * segAx;
      const t1 = (r + 1) * segAx;
      const f0 = radialFade(t0, 0);
      const f1 = radialFade(t1, 0);
      pushLine(t0, 0, 0.02, t1, 0, 0.02, axX, 0.88 * f0, 0.88 * f1);
      pushLine(0, t0, 0.02, 0, t1, 0.02, axY, 0.88 * f0, 0.88 * f1);
    }
    pushLine(0, 0, 0, 0, 0, 80, axZ, 0.92, 0.12);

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
   * Compute world/RTE pick ray `(origin, direction)` passing through viewport pixel `(px, py)`
   * for both Perspective and Orthographic 3D projection modes.
   */
  computePickRay(px: number, py: number): {
    origin: [number, number, number];
    direction: [number, number, number];
  } {
    const { eye, forward, right, up } = this.computeCameraFrame();
    const aspect = this.width / Math.max(this.height, 1);
    const tanHalf = Math.tan(FOV_RAD * 0.5);
    const ndcX = (px / Math.max(this.width, 1)) * 2 - 1;
    const ndcY = 1 - (py / Math.max(this.height, 1)) * 2;

    if (this.projectionMode === 'orthographic') {
      const halfHeight = Math.max(0.5, this.camera.distance * tanHalf);
      const halfWidth = halfHeight * aspect;
      const ox =
        this.camera.target.x -
        forward.x * 1200 +
        right.x * (ndcX * halfWidth) +
        up.x * (ndcY * halfHeight);
      const oy =
        this.camera.target.y -
        forward.y * 1200 +
        right.y * (ndcX * halfWidth) +
        up.y * (ndcY * halfHeight);
      const oz =
        this.camera.target.z -
        forward.z * 1200 +
        right.z * (ndcX * halfWidth) +
        up.z * (ndcY * halfHeight);
      return {
        origin: [ox, oy, oz],
        direction: [forward.x, forward.y, forward.z],
      };
    }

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
    const isDarkCanvas = luminance01(bg) < 0.35;
    gl.clearColor(bg[0], bg[1], bg[2], 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const { eye, forward } = this.computeCameraFrame();
    const aspect = this.width / Math.max(this.height, 1);
    const proj =
      this.projectionMode === 'orthographic'
        ? (() => {
            const hh = Math.max(0.5, this.camera.distance * Math.tan(FOV_RAD * 0.5));
            return mat4Ortho(hh * aspect, hh, -1500, 3500);
          })()
        : mat4Perspective(FOV_RAD, aspect, 0.5, 4500);
    const view = mat4LookAt(eye, this.camera.target, { x: 0, y: 0, z: 1 });
    const vp = mat4Mul(proj, view);

    // 1. Soft studio ground shadow underneath active 3D geometry
    if (this.packet && this.packetBounds && this.shadowProg && this.shadowVao) {
      const b = this.packetBounds;
      const cx = (b.minX + b.maxX) * 0.5;
      const cy = (b.minY + b.maxY) * 0.5;
      const rx = Math.max(14, (b.maxX - b.minX) * 0.85);
      const ry = Math.max(14, (b.maxY - b.minY) * 0.85);
      const sz = Math.min(0, b.minZ) - 0.04;
      gl.depthMask(false);
      gl.useProgram(this.shadowProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.shadowProg, 'u_view_proj'), false, vp);
      gl.uniform2f(gl.getUniformLocation(this.shadowProg, 'u_center'), cx, cy);
      gl.uniform2f(gl.getUniformLocation(this.shadowProg, 'u_radii'), rx, ry);
      gl.uniform1f(gl.getUniformLocation(this.shadowProg, 'u_z'), sz);
      gl.uniform1f(
        gl.getUniformLocation(this.shadowProg, 'u_max_alpha'),
        isDarkCanvas ? 0.34 : 0.19,
      );
      gl.bindVertexArray(this.shadowVao);
      gl.drawArrays(gl.TRIANGLES, 0, 6);
      gl.bindVertexArray(null);
      gl.depthMask(true);
    }

    // 2. Adaptive radial-faded 3D grid floor + X/Y/Z axes
    if (this.showGrid && this.lineProg && this.gridVao && this.gridVertexCount > 0) {
      gl.useProgram(this.lineProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.lineProg, 'u_view_proj'), false, vp);
      gl.bindVertexArray(this.gridVao);
      gl.drawArrays(gl.LINES, 0, this.gridVertexCount);
      gl.bindVertexArray(null);
    }

    // 3. 3-Point studio-lit solid triangles + per-face TopoRef hover/selection highlight
    if (this.packet && this.packet.triIndexCount > 0 && this.meshProg && this.meshVao) {
      gl.useProgram(this.meshProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.meshProg, 'u_view_proj'), false, vp);
      gl.uniform3f(gl.getUniformLocation(this.meshProg, 'u_eye_pos'), eye.x, eye.y, eye.z);
      gl.uniform1i(
        gl.getUniformLocation(this.meshProg, 'u_is_ortho'),
        this.projectionMode === 'orthographic' ? 1 : 0,
      );
      gl.uniform3f(
        gl.getUniformLocation(this.meshProg, 'u_view_forward'),
        forward.x,
        forward.y,
        forward.z,
      );
      const hi = hexToRgb01(this.theme.highlight);
      gl.uniform3f(gl.getUniformLocation(this.meshProg, 'u_highlight_color'), hi[0], hi[1], hi[2]);
      gl.uniform1i(
        gl.getUniformLocation(this.meshProg, 'u_has_picked_face'),
        this.pickedFaceId !== null ? 1 : 0,
      );
      gl.uniform1ui(
        gl.getUniformLocation(this.meshProg, 'u_picked_face_id'),
        this.pickedFaceId !== null ? this.pickedFaceId >>> 0 : 0,
      );
      gl.uniform1i(
        gl.getUniformLocation(this.meshProg, 'u_has_hover_face'),
        this.hoveredFaceId !== null ? 1 : 0,
      );
      gl.uniform1ui(
        gl.getUniformLocation(this.meshProg, 'u_hover_face_id'),
        this.hoveredFaceId !== null ? this.hoveredFaceId >>> 0 : 0,
      );

      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.15, 1.15);
      gl.bindVertexArray(this.meshVao);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.triIdxBuf);
      gl.drawElements(gl.TRIANGLES, this.packet.triIndexCount, gl.UNSIGNED_INT, 0);
      gl.disable(gl.POLYGON_OFFSET_FILL);

      // 4. Crisp anti-aliased crease edges
      if (this.packet.edgeIndexCount > 0 && this.lineProg) {
        gl.useProgram(this.lineProg);
        gl.uniformMatrix4fv(gl.getUniformLocation(this.lineProg, 'u_view_proj'), false, vp);
        gl.disableVertexAttribArray(3);
        gl.disableVertexAttribArray(2);
        gl.disableVertexAttribArray(1);
        if (isDarkCanvas) {
          gl.vertexAttrib4f(1, 0.06, 0.09, 0.14, 0.86);
        } else {
          gl.vertexAttrib4f(1, 0.08, 0.12, 0.18, 0.80);
        }
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.edgeIdxBuf);
        gl.drawElements(gl.LINES, this.packet.edgeIndexCount, gl.UNSIGNED_INT, 0);
        gl.enableVertexAttribArray(1);
        gl.enableVertexAttribArray(2);
        gl.enableVertexAttribArray(3);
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
    const isOrtho = this.projectionMode === 'orthographic';
    const orthoScale =
      this.height / Math.max(1, 2 * this.camera.distance * Math.tan(FOV_RAD * 0.5));
    const proj = (x: number, y: number, z: number): [number, number] | null => {
      if (isOrtho) {
        const dx = x - this.camera.target.x;
        const dy = y - this.camera.target.y;
        const dz = z - this.camera.target.z;
        const rx = dx * right.x + dy * right.y + dz * right.z;
        const uy = dx * up.x + dy * up.y + dz * up.z;
        return [this.width * 0.5 + rx * orthoScale, this.height * 0.5 - uy * orthoScale];
      }
      const dx = x - eye.x;
      const dy = y - eye.y;
      const dz = z - eye.z;
      const depth = dx * forward.x + dy * forward.y + dz * forward.z;
      if (depth <= 1) return null;
      const rx = dx * right.x + dy * right.y + dz * right.z;
      const uy = dx * up.x + dy * up.y + dz * up.z;
      return [
        this.width * 0.5 + (rx / depth) * fovScale,
        this.height * 0.5 - (uy / depth) * fovScale,
      ];
    };

    if (this.showGrid) {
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
    }

    if (this.packet && this.packet.edgeIndexCount > 0) {
      ctx.strokeStyle = this.theme.highlight;
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      for (let i = 0; i < this.packet.edgeIndexCount; i += 2) {
        const i0 = this.packet.edgeIndices[i] * 3;
        const i1 = this.packet.edgeIndices[i + 1] * 3;
        const p0 = proj(
          this.packet.positions[i0],
          this.packet.positions[i0 + 1],
          this.packet.positions[i0 + 2],
        );
        const p1 = proj(
          this.packet.positions[i1],
          this.packet.positions[i1 + 1],
          this.packet.positions[i1 + 2],
        );
        if (p0 && p1) {
          ctx.moveTo(p0[0], p0[1]);
          ctx.lineTo(p1[0], p1[1]);
        }
      }
      ctx.stroke();
    }
  }
}
