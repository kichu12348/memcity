/**
 * Picking and selection.
 *
 * Hover and click are resolved against the layout-derived `PickIndex` (ray vs.
 * oriented footprint boxes in a spatial grid), never by raycasting instanced
 * geometry. Hover picking runs at most once per animation frame.
 */
import type { PerspectiveCamera } from "three";
import { Raycaster, Vector2 } from "three";
import type { CityModel } from "./instancing";
import type { PickIndex, Ray3 } from "./pickIndex";

export interface HoverEvent {
  /** Function index under the pointer, or `null`. */
  funcIndex: number | null;
  clientX: number;
  clientY: number;
}

export interface PickerHandlers {
  onHover(event: HoverEvent): void;
  /** Called when a building is clicked (never for empty-space clicks). */
  onClick(funcIndex: number): void;
}

const CLICK_MAX_MOVE_PX = 5;
const CLICK_MAX_MS = 600;

export class Picker {
  private readonly raycaster = new Raycaster();
  private readonly ndc = new Vector2();
  private pendingMove: { x: number; y: number } | undefined;
  private down: { x: number; y: number; t: number } | undefined;
  private lastHover: number | null = null;
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly canvas: HTMLElement,
    private readonly camera: PerspectiveCamera,
    private readonly index: PickIndex,
    private readonly handlers: PickerHandlers,
  ) {
    const onMove = (e: PointerEvent): void => {
      if (e.buttons !== 0) {
        // Dragging (orbit): no hover work, hide the tooltip.
        this.pendingMove = undefined;
        this.emitHover(null, e.clientX, e.clientY);
        return;
      }
      this.pendingMove = { x: e.clientX, y: e.clientY };
    };
    const onLeave = (e: PointerEvent): void => {
      this.pendingMove = undefined;
      this.emitHover(null, e.clientX, e.clientY);
    };
    const onDown = (e: PointerEvent): void => {
      this.down = { x: e.clientX, y: e.clientY, t: performance.now() };
    };
    const onUp = (e: PointerEvent): void => {
      const d = this.down;
      this.down = undefined;
      if (!d || e.button !== 0) return;
      const moved = Math.hypot(e.clientX - d.x, e.clientY - d.y);
      if (moved > CLICK_MAX_MOVE_PX || performance.now() - d.t > CLICK_MAX_MS) return;
      const id = this.pickAt(e.clientX, e.clientY);
      if (id !== null) this.handlers.onClick(id);
    };
    const types = [
      ["pointermove", onMove],
      ["pointerleave", onLeave],
      ["pointerdown", onDown],
      ["pointerup", onUp],
    ] as const;
    for (const [type, handler] of types) {
      canvas.addEventListener(type, handler);
      this.cleanup.push(() => {
        canvas.removeEventListener(type, handler);
      });
    }
  }
  private emitHover(id: number | null, clientX: number, clientY: number): void {
    if (id === this.lastHover && id === null) return;
    this.lastHover = id;
    this.handlers.onHover({ funcIndex: id, clientX, clientY });
  }

  /** Function index at a client position, or `null`. */
  pickAt(clientX: number, clientY: number): number | null {
    const rect = this.canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return null;
    this.ndc.set(((clientX - rect.left) / rect.width) * 2 - 1, -((clientY - rect.top) / rect.height) * 2 + 1);
    this.camera.updateMatrixWorld();
    this.raycaster.setFromCamera(this.ndc, this.camera);
    const { origin, direction } = this.raycaster.ray;
    const ray: Ray3 = {
      ox: origin.x,
      oy: origin.y,
      oz: origin.z,
      dx: direction.x,
      dy: direction.y,
      dz: direction.z,
    };
    return this.index.pick(ray)?.id ?? null;
  }

  /** Call once per frame: resolves at most one pending hover pick. */
  update(): void {
    const move = this.pendingMove;
    if (!move) return;
    this.pendingMove = undefined;
    const id = this.pickAt(move.x, move.y);
    this.lastHover = id;
    this.handlers.onHover({ funcIndex: id, clientX: move.x, clientY: move.y });
  }

  dispose(): void {
    for (const c of this.cleanup) c();
    this.cleanup.length = 0;
  }
}

/** Tracks the selected function and keeps the `instanceSelected` attribute in sync. */
export class SelectionState {
  private current: number | null = null;
  private readonly listeners: ((selected: number | null) => void)[] = [];

  constructor(private readonly model: Pick<CityModel, "setSelected">) {}

  get selected(): number | null {
    return this.current;
  }

  onChange(listener: (selected: number | null) => void): void {
    this.listeners.push(listener);
  }

  select(funcIndex: number): void {
    this.apply(funcIndex);
  }

  clear(): void {
    this.apply(null);
  }

  private apply(next: number | null): void {
    if (next === this.current) return;
    this.current = next;
    this.model.setSelected(next);
    for (const l of this.listeners) l(next);
  }
}
