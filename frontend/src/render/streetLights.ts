/**
 * A small pool of warm point lights that follow the nearest streetlamps around a focus point
 * (the car, or the orbit target). The streets of a 50,000-lamp city glow with 8 real lights.
 *
 * The light count never changes while the pool is enabled (three.js recompiles every material when
 * it does): lights without a nearby lamp are dimmed to 0. Disabling the pool (Quality = Off) hides
 * the lights entirely.
 */
import type { Scene } from "three";
import { PointLight } from "three";
import type { PropInstance } from "../api";

export const LAMP_LIGHT_COLOR = 0xffb25e;
export const LAMP_LIGHT_COUNT = 8;
export const LAMP_LIGHT_INTENSITY = 30;
export const LAMP_LIGHT_DISTANCE = 30;
/** Lamps farther than this from the focus never get a light (m). */
export const LAMP_SEARCH_RADIUS = 80;
const CELL = 24;
/** Lamp arm length along local +X, and the height of the lantern, as fractions of the prop. */
const ARM_LENGTH = 0.69;
const HEAD_HEIGHT_FRACTION = 0.76;

export interface LampSpot {
  x: number;
  y: number;
  z: number;
}

/** Light positions (the lantern, at the end of each arm) of every `prop_streetlamp` instance. */
export function lampSpots(props: readonly PropInstance[], lampName: string, nativeHeight: number): LampSpot[] {
  const spots: LampSpot[] = [];
  for (const p of props) {
    if (p.name !== lampName) continue;
    spots.push({
      x: p.pos.x + ARM_LENGTH * Math.cos(p.rotY),
      y: p.pos.y + nativeHeight * HEAD_HEIGHT_FRACTION,
      z: p.pos.z - ARM_LENGTH * Math.sin(p.rotY),
    });
  }
  return spots;
}

const cellKey = (cx: number, cz: number): number => (cx + 524_288) * 1_048_576 + (cz + 524_288);

/** Spatial hash of lamp positions with nearest-N queries. */
export class LampIndex {
  private readonly cells = new Map<number, number[]>();

  constructor(readonly spots: readonly LampSpot[]) {
    spots.forEach((s, i) => {
      const key = cellKey(Math.floor(s.x / CELL), Math.floor(s.z / CELL));
      const list = this.cells.get(key);
      if (list) list.push(i);
      else this.cells.set(key, [i]);
    });
  }

  /** Indices of the `count` lamps nearest to `(x, z)` within `radius`, nearest first. */
  nearest(x: number, z: number, count: number, radius: number = LAMP_SEARCH_RADIUS): number[] {
    const cx = Math.floor(x / CELL);
    const cz = Math.floor(z / CELL);
    const reach = Math.ceil(radius / CELL);
    const found: { i: number; d: number }[] = [];
    for (let dz = -reach; dz <= reach; dz++) {
      for (let dx = -reach; dx <= reach; dx++) {
        for (const i of this.cells.get(cellKey(cx + dx, cz + dz)) ?? []) {
          const s = this.spots[i];
          if (!s) continue;
          const d = (s.x - x) ** 2 + (s.z - z) ** 2;
          if (d <= radius * radius) found.push({ i, d });
        }
      }
    }
    found.sort((a, b) => a.d - b.d || a.i - b.i);
    return found.slice(0, count).map((f) => f.i);
  }
}

/** Keeps `LAMP_LIGHT_COUNT` point lights on the lamps nearest to the focus. */
export class StreetLightPool {
  readonly lights: PointLight[] = [];
  private readonly assigned: (number | undefined)[] = [];
  private enabled = true;
  private lastX = Infinity;
  private lastZ = Infinity;

  constructor(
    scene: Scene,
    private readonly index: LampIndex,
    count: number = LAMP_LIGHT_COUNT,
  ) {
    for (let i = 0; i < count; i++) {
      const light = new PointLight(LAMP_LIGHT_COLOR, 0, LAMP_LIGHT_DISTANCE, 2);
      light.name = `streetlight-${String(i)}`;
      light.castShadow = false;
      scene.add(light);
      this.lights.push(light);
      this.assigned.push(undefined);
    }
  }

  get isEnabled(): boolean {
    return this.enabled;
  }

  /** Quality = Off turns the pool off. */
  setEnabled(enabled: boolean): void {
    this.enabled = enabled;
    for (const l of this.lights) l.visible = enabled;
    this.lastX = Infinity;
  }

  /** Lamp index currently lit by each light (`undefined` = idle). For tests and debugging. */
  get lit(): readonly (number | undefined)[] {
    return this.assigned;
  }

  /**
   * Reassigns the lights around `(x, z)`. Lamps that stay in range keep their light, so nothing
   * flickers while moving. Cheap when the focus has barely moved.
   */
  update(x: number, z: number): void {
    if (!this.enabled) return;
    if (Math.hypot(x - this.lastX, z - this.lastZ) < 2) return;
    this.lastX = x;
    this.lastZ = z;
    const wanted = this.index.nearest(x, z, this.lights.length);
    const wantedSet = new Set(wanted);
    const kept = new Set<number>();
    const free: number[] = [];
    this.assigned.forEach((lamp, slot) => {
      if (lamp !== undefined && wantedSet.has(lamp)) kept.add(lamp);
      else free.push(slot);
    });
    const todo = wanted.filter((lamp) => !kept.has(lamp));
    for (const slot of free) {
      const lamp = todo.shift();
      const light = this.lights[slot];
      if (!light) continue;
      this.assigned[slot] = lamp;
      const spot = lamp === undefined ? undefined : this.index.spots[lamp];
      if (spot) {
        light.position.set(spot.x, spot.y, spot.z);
        light.intensity = LAMP_LIGHT_INTENSITY;
      } else {
        light.intensity = 0;
      }
    }
  }
}