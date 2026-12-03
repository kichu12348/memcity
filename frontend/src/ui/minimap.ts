/** 2D Minimap: district rectangles, labels and the camera marker; click moves the camera. */
import type { District } from "../api";
import type { Bounds } from "../render/bounds";
import { boundsDepth, boundsWidth } from "../render/bounds";

export interface MinimapTransform {
  scale: number;
  worldToMap(x: number, z: number): { px: number; py: number };
  mapToWorld(px: number, py: number): { x: number; z: number };
}

/** Uniform fit of `bounds` into a `width` x `height` canvas (X right, Z down), centered. */
export function createMinimapTransform(
  bounds: Bounds,
  width: number,
  height: number,
  padding: number = 8,
): MinimapTransform {
  const w = Math.max(boundsWidth(bounds), 1e-6);
  const d = Math.max(boundsDepth(bounds), 1e-6);
  const scale = Math.min((width - 2 * padding) / w, (height - 2 * padding) / d);
  const ox = (width - w * scale) / 2 - bounds.minX * scale;
  const oy = (height - d * scale) / 2 - bounds.minZ * scale;
  return {
    scale,
    worldToMap: (x, z) => ({ px: x * scale + ox, py: z * scale + oy }),
    mapToWorld: (px, py) => ({ x: (px - ox) / scale, z: (py - oy) / scale }),
  };
}

export interface CameraMarker {
  x: number;
  z: number;
  /** Heading as a world-space XZ direction. */
  dirX: number;
  dirZ: number;
}

export interface MinimapHandlers {
  onMove(x: number, z: number): void;
}

const SIZE = 220;

export class Minimap {
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly base: HTMLCanvasElement;
  private readonly transform: MinimapTransform;
  private last = "";

  constructor(
    root: HTMLElement,
    districts: readonly District[],
    bounds: Bounds,
    handlers: MinimapHandlers,
  ) {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas = document.createElement("canvas");
    this.canvas.className = "minimap";
    this.canvas.width = SIZE * dpr;
    this.canvas.height = SIZE * dpr;
    this.canvas.style.width = `${String(SIZE)}px`;
    this.canvas.style.height = `${String(SIZE)}px`;
    this.canvas.setAttribute("aria-label", "Minimap (click to move the camera)");
    const ctx = this.canvas.getContext("2d");
    if (!ctx) throw new Error("2D canvas is not available for the minimap");
    this.ctx = ctx;
    ctx.scale(dpr, dpr);

    this.base = document.createElement("canvas");
    this.base.width = this.canvas.width;
    this.base.height = this.canvas.height;
    this.transform = createMinimapTransform(bounds, SIZE, SIZE);
    this.drawBase(districts, dpr);

    this.canvas.addEventListener("pointerdown", (e) => {
      const r = this.canvas.getBoundingClientRect();
      const w = this.transform.mapToWorld(
        ((e.clientX - r.left) / r.width) * SIZE,
        ((e.clientY - r.top) / r.height) * SIZE,
      );
      handlers.onMove(w.x, w.z);
    });
    root.append(this.canvas);
  }

  private drawBase(districts: readonly District[], dpr: number): void {
    const ctx = this.base.getContext("2d");
    if (!ctx) return;
    ctx.scale(dpr, dpr);
    ctx.fillStyle = "#070b1c";
    ctx.fillRect(0, 0, SIZE, SIZE);
    ctx.font = "9px system-ui, sans-serif";
    ctx.textBaseline = "top";
    for (const d of districts) {
      const a = this.transform.worldToMap(d.rect.x, d.rect.z);
      const w = d.rect.width * this.transform.scale;
      const h = d.rect.depth * this.transform.scale;
      const [r, g, b] = d.tint.map((c) => Math.round(Math.min(Math.max(c, 0), 1) * 255));
      ctx.fillStyle = `rgba(${String(r ?? 90)}, ${String(g ?? 90)}, ${String(b ?? 120)}, 0.45)`;
      ctx.fillRect(a.px, a.py, w, h);
      ctx.strokeStyle = d.special ? "#ff9a3c" : "rgba(160, 190, 255, 0.55)";
      ctx.lineWidth = d.special ? 1.5 : 1;
      ctx.strokeRect(a.px + 0.5, a.py + 0.5, Math.max(w - 1, 0), Math.max(h - 1, 0));
      if (w > 14 && h > 10) {
        ctx.save();
        ctx.beginPath();
        ctx.rect(a.px, a.py, w, h);
        ctx.clip();
        ctx.fillStyle = "#e6edff";
        ctx.fillText(d.label, a.px + 3, a.py + 2);
        ctx.restore();
      }
    }
  }

  /** Redraws the camera marker (skipped when nothing visible changed). */
  update(marker: CameraMarker): void {
    const key = `${marker.x.toFixed(1)}|${marker.z.toFixed(1)}|${marker.dirX.toFixed(2)}|${marker.dirZ.toFixed(2)}`;
    if (key === this.last) return;
    this.last = key;
    const ctx = this.ctx;
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(this.base, 0, 0);
    ctx.restore();
    const p = this.transform.worldToMap(marker.x, marker.z);
    const len = Math.hypot(marker.dirX, marker.dirZ);
    const ang = len > 1e-6 ? Math.atan2(marker.dirZ, marker.dirX) : -Math.PI / 2;
    ctx.save();
    ctx.translate(p.px, p.py);
    ctx.rotate(ang);
    ctx.fillStyle = "#ffd34d";
    ctx.strokeStyle = "#000";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(7, 0);
    ctx.lineTo(-5, 4.5);
    ctx.lineTo(-3, 0);
    ctx.lineTo(-5, -4.5);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    ctx.restore();
  }
}
