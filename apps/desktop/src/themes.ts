import type { ThemeName, ThemeTokens } from './types';

/** Default light drafting theme closely honoring the mood of the user's reference image. */
export const LIGHT_THEME: ThemeTokens = {
  ribbon: '#F3F3F3',
  canvas: '#FFFDF2',
  gridMajor: '#CFC9B0',
  gridMinor: '#E7E3CE',
  panel: '#F0F0F2',
  text: '#1C1C1E',
  highlight: '#2B6CB0',
};

/** Neutral dark drafting theme (no purple-on-dark trope; crisp slate/charcoal engineering tone). */
export const DARK_THEME: ThemeTokens = {
  ribbon: '#2C2D30',
  canvas: '#1B1F24',
  gridMajor: '#38414C',
  gridMinor: '#262D35',
  panel: '#25262A',
  text: '#E8EAED',
  highlight: '#4DA3FF',
};

export const THEME_PRESETS: Record<'light' | 'dark', ThemeTokens> = {
  light: LIGHT_THEME,
  dark: DARK_THEME,
};

function hexToRgb(hex: string): [number, number, number] | null {
  const clean = hex.trim().replace('#', '');
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  return [
    Number.parseInt(clean.slice(0, 2), 16),
    Number.parseInt(clean.slice(2, 4), 16),
    Number.parseInt(clean.slice(4, 6), 16),
  ];
}

function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    '#' +
    [clamp(r), clamp(g), clamp(b)]
      .map((n) => n.toString(16).padStart(2, '0'))
      .join('')
  );
}

/** Derive a softer minor grid color blended toward the canvas background. */
export function deriveMinorGrid(gridMajor: string, canvas: string): string {
  const g = hexToRgb(gridMajor);
  const c = hexToRgb(canvas);
  if (!g || !c) return gridMajor;
  return rgbToHex(
    g[0] * 0.45 + c[0] * 0.55,
    g[1] * 0.45 + c[1] * 0.55,
    g[2] * 0.45 + c[2] * 0.55,
  );
}

/** Compute relative luminance to tell whether a surface is dark. */
export function isDarkColor(hex: string): boolean {
  const rgb = hexToRgb(hex);
  if (!rgb) return false;
  const [r, g, b] = rgb.map((v) => v / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.45;
}

export function applyThemeToDocument(themeName: ThemeName, tokens: ThemeTokens): void {
  const root = document.documentElement;
  const darkSurface = isDarkColor(tokens.panel) || isDarkColor(tokens.ribbon);
  root.dataset.theme = themeName;
  root.style.colorScheme = darkSurface ? 'dark' : 'light';

  const minor = deriveMinorGrid(tokens.gridMajor, tokens.canvas);
  const frameBg = darkSurface ? '#1E1F22' : '#D6D6D8';
  const borderCol = darkSurface ? '#3D4045' : '#C9C9CE';
  const headerBg = darkSurface ? '#18191B' : '#3A3A3C';
  const mutedText = darkSurface ? '#A4A9B2' : '#585A61';
  const cmdInputBg = darkSurface ? '#222428' : '#FFFFFF';

  root.style.setProperty('--dc-header-bg', headerBg);
  root.style.setProperty('--dc-ribbon-bg', tokens.ribbon);
  root.style.setProperty('--dc-canvas-bg', tokens.canvas);
  root.style.setProperty('--dc-grid-major', tokens.gridMajor);
  root.style.setProperty('--dc-grid-minor', minor);
  root.style.setProperty('--dc-panel-bg', tokens.panel);
  root.style.setProperty('--dc-frame-bg', frameBg);
  root.style.setProperty('--dc-border', borderCol);
  root.style.setProperty('--dc-text', tokens.text);
  root.style.setProperty('--dc-text-muted', mutedText);
  root.style.setProperty('--dc-highlight', tokens.highlight);
  root.style.setProperty('--dc-cmd-input-bg', cmdInputBg);
}
