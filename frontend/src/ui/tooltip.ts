/** Hover Tooltip: function name, address, size and Section name. */
import type { FunctionRecord, Section } from "../api";
import { formatSize } from "../api";

export interface TooltipContent {
  name: string;
  addr: string;
  size: string;
  section: string;
}

export function tooltipContent(fn: FunctionRecord, sections: readonly Section[]): TooltipContent {
  return {
    name: fn.demangledName.length > 0 ? fn.demangledName : fn.rawName,
    addr: fn.addr,
    size: formatSize(fn.size),
    section: sections[fn.sectionIndex]?.name ?? "?",
  };
}

export class Tooltip {
  private readonly el: HTMLElement;

  constructor(root: HTMLElement) {
    this.el = document.createElement("div");
    this.el.className = "tooltip";
    this.el.hidden = true;
    root.append(this.el);
  }

  show(content: TooltipContent, clientX: number, clientY: number): void {
    this.el.replaceChildren();
    const title = document.createElement("div");
    title.className = "tooltip-name";
    title.textContent = content.name;
    this.el.append(title);
    for (const [k, v] of [
      ["addr", content.addr],
      ["size", content.size],
      ["section", content.section],
    ] as const) {
      const row = document.createElement("div");
      row.className = "tooltip-row";
      row.textContent = `${k}: ${v}`;
      this.el.append(row);
    }
    this.el.hidden = false;
    const pad = 14;
    const maxX = window.innerWidth - this.el.offsetWidth - 8;
    const maxY = window.innerHeight - this.el.offsetHeight - 8;
    this.el.style.left = `${String(Math.max(0, Math.min(clientX + pad, maxX)))}px`;
    this.el.style.top = `${String(Math.max(0, Math.min(clientY + pad, maxY)))}px`;
  }

  hide(): void {
    this.el.hidden = true;
  }
}
