/**
 * Window_Shader: `onBeforeCompile` patch for the `windows` material (and a small
 * highlight patch for the `body` material).
 *
 * In every shipped building `.glb` the `windows` primitive has one constant UV per
 * window quad (all four vertices share the same (u, v), each in 0..1 and different per
 * window). So `vUv.x` is a per-window random value in 0..1 and the rule
 * "lit when vUv.x < Lit_Fraction" lights exactly `litFraction` of the windows.
 * `vUv.y` blends warm tungsten to a cool tone. A UV-hash selects the slowly
 * flickering subset. The patch uses its own varying (`vWindowUv`) carrying the `uv`
 * attribute, because three.js only declares `vUv` when a texture map is present.
 */
import type { Material } from "three";
import { Color } from "three";

/** Pure mirror of the shader rule: a window is lit when `uvX < litFraction`. */
export function isWindowLit(uvX: number, litFraction: number): boolean {
  return uvX < litFraction;
}

/** Fraction of lit windows (by UV hash) that flicker slowly. */
export const FLICKER_SUBSET_FRACTION = 0.18;
/** Windows of ruin archetypes are additionally dimmed to this factor. */
export const RUIN_DIM_FACTOR = 0.55;
/** HDR emissive intensity of a lit window (above the bloom threshold). */
export const WINDOW_INTENSITY = 1.7;
/** HDR emissive intensity of windows of the selected building. */
export const SELECTED_INTENSITY = 2.6;

export const WARM_TUNGSTEN = new Color(1.0, 0.7, 0.36);
export const COOL_TONE = new Color(0.55, 0.74, 1.0);

/** Pure mirror of the shader hash used to pick the flickering subset. */
export function windowHash(u: number, v: number): number {
  let px = fract(u * 123.34);
  let py = fract(v * 456.21);
  const d = px * (px + 45.32) + py * (py + 45.32);
  px += d;
  py += d;
  return fract(px * py);
}

function fract(x: number): number {
  return x - Math.floor(x);
}

/** Pure mirror: does this window belong to the flickering subset? */
export function isFlickerWindow(u: number, v: number): boolean {
  return windowHash(v * 17.0, u * 17.0) < FLICKER_SUBSET_FRACTION;
}

export interface TimeUniform {
  value: number;
}

export function createTimeUniform(): TimeUniform {
  return { value: 0 };
}

type CompileParams = Parameters<Material["onBeforeCompile"]>[0];

const f = (n: number): string => n.toFixed(4);
const vec3 = (c: Color): string => `vec3(${f(c.r)}, ${f(c.g)}, ${f(c.b)})`;

const VERT_DECL = /* glsl */ `
attribute float instanceLitFraction;
attribute float instanceSelected;
varying vec2 vWindowUv;
varying float vInstLit;
varying float vInstSel;
`;

const VERT_BODY = /* glsl */ `
vWindowUv = uv;
vInstLit = instanceLitFraction;
vInstSel = instanceSelected;
`;

const FRAG_DECL = /* glsl */ `
varying vec2 vWindowUv;
varying float vInstLit;
varying float vInstSel;
uniform float uTime;
uniform float uRuin;
float memcityHash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
`;

const FRAG_WINDOW = /* glsl */ `
{
  // Lit rule: vUv.x < instanceLitFraction.
  float lit = 1.0 - step(vInstLit, vWindowUv.x);
  float h = memcityHash(vWindowUv.yx * 17.0);
  float h2 = memcityHash(vWindowUv * 29.0);
  // Slow flicker on a UV-selected subset of the lit windows.
  float flickerSel = 1.0 - step(${f(FLICKER_SUBSET_FRACTION)}, h);
  float slow = 0.5 + 0.5 * sin(uTime * 0.9 + h2 * 62.8);
  float flicker = 1.0 - flickerSel * 0.55 * smoothstep(0.55, 1.0, slow);
  // Ruins: mostly dark, irregular flicker.
  float irregular = smoothstep(0.1, 0.8, sin(uTime * 3.1 + h * 40.0) * sin(uTime * 1.7 + h2 * 91.0) * 0.5 + 0.5);
  float ruinFactor = ${f(RUIN_DIM_FACTOR)} * irregular;
  flicker = mix(flicker, ruinFactor, uRuin);

  float intensity = lit * flicker * ${f(WINDOW_INTENSITY)};
  vec3 tone = mix(${vec3(WARM_TUNGSTEN)}, ${vec3(COOL_TONE)}, clamp(vWindowUv.y, 0.0, 1.0));

  // Selected building: every window at full brightness, pulsing.
  if (vInstSel > 0.5) {
    float pulse = 0.85 + 0.3 * sin(uTime * 4.0);
    intensity = ${f(SELECTED_INTENSITY)} * pulse;
    tone = mix(tone, vec3(1.0), 0.35);
  }
  diffuseColor.rgb *= mix(0.12, 0.35, lit);
  totalEmissiveRadiance = tone * intensity;
}
`;

const FRAG_BODY_HIGHLIGHT = /* glsl */ `
{
  float pulse = 0.8 + 0.4 * sin(uTime * 4.0);
  totalEmissiveRadiance += vec3(0.30, 0.62, 1.0) * vInstSel * pulse * 0.9;
}
`;

function patchVertex(shader: string): string {
  return shader
    .replace("#include <common>", `#include <common>\n${VERT_DECL}`)
    .replace("#include <begin_vertex>", `#include <begin_vertex>\n${VERT_BODY}`);
}

function patchFragment(shader: string, body: string): string {
  return shader
    .replace("#include <common>", `#include <common>\n${FRAG_DECL}`)
    .replace("#include <emissivemap_fragment>", `#include <emissivemap_fragment>\n${body}`);
}

export interface WindowShaderOptions {
  /** True for ruin archetypes: windows stay mostly dark with irregular flicker. */
  ruin: boolean;
  time: TimeUniform;
}

/**
 * Patches a `windows` material in place. Geometry using this material must provide the
 * `instanceLitFraction` and `instanceSelected` instanced attributes.
 */
export function applyWindowShader(material: Material, options: WindowShaderOptions): void {
  material.onBeforeCompile = (shader: CompileParams): void => {
    shader.uniforms["uTime"] = options.time;
    shader.uniforms["uRuin"] = { value: options.ruin ? 1 : 0 };
    shader.vertexShader = patchVertex(shader.vertexShader);
    shader.fragmentShader = patchFragment(shader.fragmentShader, FRAG_WINDOW);
  };
  material.customProgramCacheKey = (): string => "memcity-window-v1";
  material.needsUpdate = true;
}

/** Patches a `body` material: a pulsing cool glow while its instance is selected. */
export function applyBodyHighlight(material: Material, time: TimeUniform): void {
  material.onBeforeCompile = (shader: CompileParams): void => {
    shader.uniforms["uTime"] = time;
    shader.uniforms["uRuin"] = { value: 0 };
    shader.vertexShader = patchVertex(shader.vertexShader);
    shader.fragmentShader = patchFragment(shader.fragmentShader, FRAG_BODY_HIGHLIGHT);
  };
  material.customProgramCacheKey = (): string => "memcity-body-v1";
  material.needsUpdate = true;
}
