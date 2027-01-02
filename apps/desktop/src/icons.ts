/**
 * 100% original geometric SVG icon set for Draften (`24x24` grid).
 *
 * Strictly obeys §8C rules:
 * - Maximum 5 semantic colors across all tabs.
 * - Only 2–4 primary tools per panel receive semantic accent color;
 *   all secondary icons stay monochrome (`currentColor`).
 * - Colors can be disabled cleanly by the user via `data-icons="mono"`.
 */
export type IconRole = 'mono' | 'create' | 'precision' | 'modify' | 'annotate' | 'danger';

export const ICON_PATHS: Record<string, string> = {
  select:
    '<path d="M5 3l14 9-6.5 1.4L9.2 20 5 3z" stroke-linejoin="round"/>',
  line:
    '<line x1="5" y1="19" x2="19" y2="5"/><circle cx="5" cy="19" r="2"/><circle cx="19" cy="5" r="2"/>',
  circle:
    '<circle cx="12" cy="12" r="7.5"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/>',
  delete:
    '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/>',
  undo:
    '<path d="M9 14L4 9l5-5"/><path d="M4 9h9a6 6 0 0 1 0 12h-2"/>',
  redo:
    '<path d="M15 14l5-5-5-5"/><path d="M20 9h-9a6 6 0 0 0 0 12h2"/>',
  search:
    '<circle cx="10.5" cy="10.5" r="6"/><line x1="15.2" y1="15.2" x2="20" y2="20"/>',
  grid:
    '<rect x="4" y="4" width="16" height="16" rx="1"/><line x1="9.3" y1="4" x2="9.3" y2="20"/><line x1="14.7" y1="4" x2="14.7" y2="20"/><line x1="4" y1="9.3" x2="20" y2="9.3"/><line x1="4" y1="14.7" x2="20" y2="14.7"/>',
  snap:
    '<path d="M7 4v8a5 5 0 0 0 10 0V4"/><line x1="5" y1="7" x2="9" y2="7"/><line x1="15" y1="7" x2="19" y2="7"/>',
  fit:
    '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/><rect x="8.5" y="8.5" width="7" height="7"/>',
  cube:
    '<polygon points="12,3 20,7.5 20,16.5 12,21 4,16.5 4,7.5"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>',
  top:
    '<rect x="5" y="5" width="14" height="14" rx="1"/><line x1="5" y1="9" x2="19" y2="9" stroke-width="2.4"/>',
  front:
    '<rect x="5" y="5" width="14" height="14" rx="1"/><line x1="5" y1="15" x2="19" y2="15" stroke-width="2.4"/>',
  right:
    '<rect x="5" y="5" width="14" height="14" rx="1"/><line x1="15" y1="5" x2="15" y2="19" stroke-width="2.4"/>',
  fileNew:
    '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/><line x1="12" y1="11" x2="12" y2="17"/><line x1="9" y1="14" x2="15" y2="14"/>',
  save:
    '<path d="M5 4h11l3 3v13H5z"/><rect x="8" y="4" width="6" height="5"/><rect x="8" y="13" width="8" height="7"/>',
  open:
    '<path d="M3 7h6l2 2h10v10H3z"/><path d="M3 10h18"/>',
  migrate:
    '<path d="M4 12a8 8 0 0 1 13.7-5.6L20 9"/><path d="M20 4v5h-5"/><path d="M20 12a8 8 0 0 1-13.7 5.6L4 15"/><path d="M4 20v-5h5"/>',
  preview:
    '<path d="M2 12s4-6 10-6 10 6 10 6-4 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.8"/>',
  check:
    '<path d="M5 12.5l4.5 4.5L19 7"/>',
  close:
    '<line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/>',
  extrude:
    '<rect x="5" y="13" width="14" height="6"/><path d="M5 13l3-7h8l3 7"/><path d="M12 10V4M9.5 6.5L12 4l2.5 2.5"/>',
  sketch3d:
    '<path d="M5 16l6-10 8 4-6 10z"/><circle cx="5" cy="16" r="1.5"/><circle cx="11" cy="6" r="1.5"/><circle cx="19" cy="10" r="1.5"/>',
  settings:
    '<circle cx="12" cy="12" r="3.2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1"/>',
  palette:
    '<path d="M12 3a9 9 0 1 0 0 18h1.5a2.5 2.5 0 0 0 0-5H12a2 2 0 0 1-2-2 2 2 0 0 1 2-2h4a5 5 0 0 0 0-9z"/><circle cx="8" cy="10" r="1" fill="currentColor"/><circle cx="11" cy="7.5" r="1" fill="currentColor"/><circle cx="15" cy="8.5" r="1" fill="currentColor"/>',
  help:
    '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.2a2.6 2.6 0 1 1 3.7 2.4c-.9.4-1.2 1-1.2 2"/><circle cx="12" cy="17" r="0.8" fill="currentColor" stroke="none"/>',
  layers:
    '<polygon points="12,4 21,8.5 12,13 3,8.5"/><path d="M3 12.5L12 17l9-4.5M3 16.5L12 21l9-4.5"/>',
  ruler:
    '<rect x="3" y="8" width="18" height="8" rx="1"/><line x1="7" y1="8" x2="7" y2="11.5"/><line x1="11" y1="8" x2="11" y2="13"/><line x1="15" y1="8" x2="15" y2="11.5"/>',
  spark:
    '<path d="M12 3l1.9 5.5L19.5 10l-5.6 1.9L12 17.5l-1.9-5.6L4.5 10l5.6-1.5z"/>',
  polyline:
    '<polyline points="4,17 9,7 15,15 20,6"/><circle cx="4" cy="17" r="1.4" fill="currentColor" stroke="none"/><circle cx="9" cy="7" r="1.4" fill="currentColor" stroke="none"/><circle cx="15" cy="15" r="1.4" fill="currentColor" stroke="none"/><circle cx="20" cy="6" r="1.4" fill="currentColor" stroke="none"/>',
  arc:
    '<path d="M5 17a9 9 0 0 1 14-7"/><circle cx="5" cy="17" r="1.4" fill="currentColor" stroke="none"/><circle cx="19" cy="10" r="1.4" fill="currentColor" stroke="none"/>',
  ellipse:
    '<ellipse cx="12" cy="12" rx="9" ry="5.5"/><circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none"/>',
  polygon:
    '<polygon points="12,3.5 19.4,7.8 19.4,16.2 12,20.5 4.6,16.2 4.6,7.8"/>',
  spline:
    '<path d="M4 17C7 5 17 19 20 7"/><circle cx="4" cy="17" r="1.3" fill="currentColor" stroke="none"/><circle cx="20" cy="7" r="1.3" fill="currentColor" stroke="none"/>',
  move:
    '<path d="M12 3v18M3 12h18M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3"/>',
  copy:
    '<rect x="8" y="8" width="11" height="11" rx="1"/><path d="M16 8V5H5v11h3"/>',
  rotate:
    '<path d="M20 12a8 8 0 1 1-2.3-5.7"/><polyline points="16 4 20 6 18 10"/>',
  scale:
    '<rect x="4" y="10" width="8" height="10" rx="1"/><path d="M12 10l8-6M15 4h5v5"/>',
  mirror:
    '<line x1="12" y1="3" x2="12" y2="21" stroke-dasharray="2.5 2.5"/><polygon points="4,17 9,7 9,17"/><polygon points="20,17 15,7 15,17"/>',
  offset:
    '<path d="M5 17L17 5"/><path d="M9 20L20 9" stroke-dasharray="3 2"/>',
  trim:
    '<line x1="4" y1="18" x2="13" y2="9"/><line x1="14" y1="8" x2="20" y2="2" stroke-dasharray="2.5 2.5"/><line x1="8" y1="4" x2="19" y2="15"/>',
  extend:
    '<line x1="4" y1="18" x2="11" y2="11"/><line x1="11" y1="11" x2="16" y2="6" stroke-dasharray="2.5 2"/><line x1="16" y1="3" x2="16" y2="19"/>',
  fillet:
    '<path d="M5 19V11a6 6 0 0 1 6-6h8"/><path d="M5 11V5h6" stroke-dasharray="2 2"/>',
  chamfer:
    '<path d="M5 19V11l6-6h8"/><path d="M5 11V5h6" stroke-dasharray="2 2"/>',
  osnap:
    '<rect x="6" y="6" width="12" height="12"/><circle cx="12" cy="12" r="2" fill="currentColor" stroke="none"/>',
  ortho:
    '<path d="M5 19V5M5 19h14"/><rect x="5" y="15" width="4" height="4"/>',
  polar:
    '<path d="M5 19h14M5 19L15 5"/><path d="M11 19a6 6 0 0 0-2.5-4.9"/>',
  dimLinear:
    '<line x1="4" y1="7" x2="4" y2="19"/><line x1="20" y1="7" x2="20" y2="19"/><line x1="4" y1="12" x2="20" y2="12"/><polyline points="7,9.5 4,12 7,14.5"/><polyline points="17,9.5 20,12 17,14.5"/>',
  dimRadius:
    '<circle cx="10" cy="14" r="6"/><line x1="10" y1="14" x2="18.5" y2="5.5"/><polyline points="14.5,5.5 18.5,5.5 18.5,9.5"/>',
  dimAngular:
    '<path d="M5 19h15M5 19L16 5"/><path d="M13 19a8 8 0 0 0-3-6.2"/>',
  text:
    '<path d="M5 6h14M12 6v13M8.5 19h7"/>',
  leader:
    '<polyline points="4,18 11,9 20,9"/><polyline points="5.5,14 4,18 8,16.5"/>',
  hatch:
    '<rect x="4" y="4" width="16" height="16"/><line x1="4" y1="10" x2="10" y2="4"/><line x1="4" y1="17" x2="17" y2="4"/><line x1="8" y1="20" x2="20" y2="8"/><line x1="15" y1="20" x2="20" y2="15"/>',
  block:
    '<rect x="4" y="4" width="16" height="16" stroke-dasharray="2.5 2"/><circle cx="12" cy="12" r="4"/><line x1="12" y1="6" x2="12" y2="18"/><line x1="6" y1="12" x2="18" y2="12"/>',
  paperLayout:
    '<rect x="3" y="5" width="18" height="14" rx="1"/><rect x="5" y="7" width="14" height="10"/><rect x="12" y="13" width="7" height="4"/>',
  eye:
    '<path d="M2 12s3.8-6 10-6 10 6 10 6-3.8 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.6"/>',
  eyeOff:
    '<path d="M3 3l18 18"/><path d="M10.6 6.2A10 10 0 0 1 22 12s-1.5 2.4-4 4.1"/><path d="M6.6 6.6C4 8.3 2 12 2 12s3.8 6 10 6c1.5 0 2.9-.3 4.2-.8"/>',
  lock:
    '<rect x="5" y="11" width="14" height="10" rx="1.5"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  unlock:
    '<rect x="5" y="11" width="14" height="10" rx="1.5"/><path d="M8 11V8a4 4 0 0 1 7.6-1.6"/>',
  cut3d:
    '<rect x="4" y="9" width="16" height="11" rx="1"/><ellipse cx="12" cy="9" rx="4.2" ry="2"/><path d="M12 3v7M9.5 7.5L12 10l2.5-2.5"/>',
  revolve:
    '<line x1="6" y1="3" x2="6" y2="21" stroke-dasharray="2.5 2"/><rect x="11" y="7" width="7" height="10" rx="1"/><path d="M9 5.5a6.5 3 0 1 1 0 13"/>',
  faceSketch:
    '<polygon points="12,3.5 20,8 12,12.5 4,8"/><path d="M4 8v8l8 4.5 8-4.5V8"/><circle cx="12" cy="8" r="2.2"/>',
  boolUnion:
    '<circle cx="9.2" cy="12" r="5.5"/><circle cx="14.8" cy="12" r="5.5"/>',
  boolSubtract:
    '<circle cx="9.2" cy="12" r="5.5"/><circle cx="14.8" cy="12" r="5.5" stroke-dasharray="2.4 2"/>',
  boolIntersect:
    '<circle cx="9.2" cy="12" r="5.5" stroke-dasharray="2 2"/><circle cx="14.8" cy="12" r="5.5" stroke-dasharray="2 2"/><path d="M12 7.3a5.5 5.5 0 0 1 0 9.4 5.5 5.5 0 0 1 0-9.4z"/>',
  rect:
    '<rect x="4.5" y="6.5" width="15" height="11" rx="0.8"/><circle cx="4.5" cy="6.5" r="1.4" fill="currentColor" stroke="none"/><circle cx="19.5" cy="17.5" r="1.4" fill="currentColor" stroke="none"/>',
  xline:
    '<line x1="2.5" y1="21.5" x2="21.5" y2="2.5" stroke-dasharray="3 2"/><polyline points="6,21.5 2.5,21.5 2.5,18"/><polyline points="18,2.5 21.5,2.5 21.5,6"/><circle cx="12" cy="12" r="1.7" fill="currentColor" stroke="none"/>',
  ray:
    '<circle cx="5" cy="19" r="2.1"/><line x1="6.5" y1="17.5" x2="21" y2="3" stroke-dasharray="3.5 2"/><polyline points="16.5,3 21,3 21,7.5"/>',
  cleanDoc:
    '<path d="M14 4l6 6-9.5 9.5H4.5v-6L14 4z"/><line x1="11.5" y1="6.5" x2="17.5" y2="12.5"/><line x1="15" y1="20" x2="21" y2="20"/>',
  matchStyle:
    '<path d="M14 4l6 6-8 8H6v-6l8-8z"/><path d="M4 20h16" stroke-dasharray="2.5 2"/>',
  perspective:
    '<polygon points="4,6 20,6 16.5,18 7.5,18"/><line x1="12" y1="6" x2="12" y2="18" stroke-dasharray="2 2"/>',
  suppress:
    '<rect x="4.5" y="4.5" width="15" height="15" rx="2"/><line x1="8.5" y1="9" x2="8.5" y2="15"/><line x1="15.5" y1="9" x2="15.5" y2="15"/>',
  rollback:
    '<line x1="4" y1="14" x2="20" y2="14" stroke-width="2.2"/><polyline points="9,9 12,6 15,9"/><line x1="12" y1="6" x2="12" y2="14"/>',
  sidebar:
    '<rect x="3.5" y="4.5" width="17" height="15" rx="1.8"/><line x1="9" y1="4.5" x2="9" y2="19.5"/>',
};

export function renderIcon(name: keyof typeof ICON_PATHS, role: IconRole = 'mono', size = 20): string {
  const path = ICON_PATHS[name] ?? '';
  return `<svg class="dc-icon dc-icon-${role}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" shape-rendering="geometricPrecision" aria-hidden="true">${path}</svg>`;
}
