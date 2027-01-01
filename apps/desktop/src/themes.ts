import type { ThemeName, ThemeTokens } from './types';

/** Default light CAD theme: clean neutral drafting surface with crisp grid & RGB axes. */
export const LIGHT_THEME: ThemeTokens = {
  ribbon: '#F3F4F6',
  canvas: '#F8F9FA',
  gridMajor: '#CBD2DC',
  gridMinor: '#E7EBEF',
  axisX: '#DC2626',
  axisY: '#16A34A',
  axisZ: '#2563EB',
  panel: '#F0F1F3',
  text: '#1C1E21',
  highlight: '#2563EB',
};

/** Neutral dark CAD theme: balanced slate/charcoal contrast with clean cool-grey grid. */
export const DARK_THEME: ThemeTokens = {
  ribbon: '#2B2E33',
  canvas: '#161A20',
  gridMajor: '#343D4A',
  gridMinor: '#222832',
  axisX: '#EF4444',
  axisY: '#22C55E',
  axisZ: '#3B82F6',
  panel: '#23262B',
  text: '#E6E9EE',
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

/** Derive a softer minor grid color blended toward the canvas background (for legacy JSON migration). */
export function deriveMinorGrid(gridMajor: string, canvas: string): string {
  const g = hexToRgb(gridMajor);
  const c = hexToRgb(canvas);
  if (!g || !c) return gridMajor;
  return rgbToHex(
    g[0] * 0.42 + c[0] * 0.58,
    g[1] * 0.42 + c[1] * 0.58,
    g[2] * 0.42 + c[2] * 0.58,
  );
}

/** Compute relative luminance to tell whether a surface is dark. */
export function isDarkColor(hex: string): boolean {
  const rgb = hexToRgb(hex);
  if (!rgb) return false;
  const [r, g, b] = rgb.map((v) => v / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.45;
}

/** Fill missing axis tokens cleanly when loading older saved themes. */
export function normalizeThemeTokens(partial: Partial<ThemeTokens>, darkHint = false): ThemeTokens {
  const base = darkHint || (partial.canvas ? isDarkColor(partial.canvas) : false)
    ? DARK_THEME
    : LIGHT_THEME;
  return {
    ribbon: partial.ribbon ?? base.ribbon,
    canvas: partial.canvas ?? base.canvas,
    gridMajor: partial.gridMajor ?? base.gridMajor,
    gridMinor: partial.gridMinor ?? (partial.gridMajor && partial.canvas
      ? deriveMinorGrid(partial.gridMajor, partial.canvas)
      : base.gridMinor),
    axisX: partial.axisX ?? base.axisX,
    axisY: partial.axisY ?? base.axisY,
    axisZ: partial.axisZ ?? base.axisZ,
    panel: partial.panel ?? base.panel,
    text: partial.text ?? base.text,
    highlight: partial.highlight ?? base.highlight,
  };
}

export function applyThemeToDocument(themeName: ThemeName, tokens: ThemeTokens): void {
  const root = document.documentElement;
  const darkSurface = isDarkColor(tokens.panel) || isDarkColor(tokens.ribbon);
  root.dataset.theme = themeName;
  root.style.colorScheme = darkSurface ? 'dark' : 'light';

  const frameBg = darkSurface ? '#1B1E23' : '#D9DCE0';
  const borderCol = darkSurface ? '#3B414A' : '#C8CDD4';
  const headerBg = darkSurface ? '#16191D' : '#353941';
  const mutedText = darkSurface ? '#9EA6B2' : '#585E67';
  const cmdInputBg = darkSurface ? '#1E2228' : '#FFFFFF';

  root.style.setProperty('--dc-header-bg', headerBg);
  root.style.setProperty('--dc-ribbon-bg', tokens.ribbon);
  root.style.setProperty('--dc-canvas-bg', tokens.canvas);
  root.style.setProperty('--dc-grid-major', tokens.gridMajor);
  root.style.setProperty('--dc-grid-minor', tokens.gridMinor);
  root.style.setProperty('--dc-axis-x', tokens.axisX);
  root.style.setProperty('--dc-axis-y', tokens.axisY);
  root.style.setProperty('--dc-axis-z', tokens.axisZ);
  root.style.setProperty('--dc-panel-bg', tokens.panel);
  root.style.setProperty('--dc-frame-bg', frameBg);
  root.style.setProperty('--dc-border', borderCol);
  root.style.setProperty('--dc-text', tokens.text);
  root.style.setProperty('--dc-text-muted', mutedText);
  root.style.setProperty('--dc-highlight', tokens.highlight);
  root.style.setProperty('--dc-cmd-input-bg', cmdInputBg);
}
