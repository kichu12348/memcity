/**
 * Side_Panel: dark panel with function details, a loading indicator while the Tier 2
 * request is pending, the instruction list, clickable outgoing calls, the Error_Body
 * message on failure and the Explain button. Closing it deselects (handled by caller).
 */
import type { DisasmResponse, FunctionRecord, Section } from "../api";
import { formatSize } from "../api";
import type { ExplainModel } from "./explainButton";
import { mountExplainButton } from "./explainButton";

export interface PanelHandlers {
  /** Close button pressed. */
  onClose(): void;
  /** A known call target entry was clicked. */
  onCallClick(addr: string): void;
}

const ROWS_PER_CHUNK = 1500;

export class SidePanel {
  private readonly root: HTMLElement;
  private readonly title: HTMLElement;
  private readonly details: HTMLElement;
  private readonly body: HTMLElement;
  private renderToken = 0;

  constructor(
    root: HTMLElement,
    private readonly explain: ExplainModel,
    private readonly handlers: PanelHandlers,
  ) {
    this.root = root;
    this.root.classList.add("side-panel");
    this.root.hidden = true;

    const header = document.createElement("div");
    header.className = "panel-header";
    this.title = document.createElement("h2");
    this.title.className = "panel-title";
    const close = document.createElement("button");
    close.type = "button";
    close.className = "panel-close";
    close.textContent = "\u00d7";
    close.setAttribute("aria-label", "Close panel");
    close.addEventListener("click", () => {
      this.handlers.onClose();
    });
    header.append(this.title, close);

    this.details = document.createElement("dl");
    this.details.className = "panel-details";

    const explainRoot = document.createElement("div");
    explainRoot.className = "panel-explain";
    mountExplainButton(explainRoot, explain);

    this.body = document.createElement("div");
    this.body.className = "panel-body";

    this.root.append(header, this.details, explainRoot, this.body);
  }

  get isOpen(): boolean {
    return !this.root.hidden;
  }

  /** Shows the panel for a function and enters the loading state. */
  open(fn: FunctionRecord, sections: readonly Section[]): void {
    this.renderToken++;
    this.root.hidden = false;
    this.title.textContent = fn.demangledName.length > 0 ? fn.demangledName : fn.rawName;
    this.details.replaceChildren();
    const rows: [string, string][] = [
      ["raw name", fn.rawName],
      ["address", fn.addr],
      ["size", formatSize(fn.size)],
      ["section", sections[fn.sectionIndex]?.name ?? "?"],
      ["role", fn.role],
      ["entropy", fn.entropy.toFixed(3)],
    ];
    for (const [k, v] of rows) {
      const dt = document.createElement("dt");
      dt.textContent = k;
      const dd = document.createElement("dd");
      dd.textContent = v;
      this.details.append(dt, dd);
    }
    this.explain.reset(fn.addr);
    this.showLoading();
  }

  close(): void {
    this.renderToken++;
    this.root.hidden = true;
    this.body.replaceChildren();
    this.explain.reset(null);
  }

  showLoading(): void {
    this.renderToken++;
    this.body.replaceChildren();
    const loading = document.createElement("div");
    loading.className = "panel-loading";
    loading.setAttribute("role", "status");
    const spinner = document.createElement("span");
    spinner.className = "spinner";
    const text = document.createElement("span");
    text.textContent = "Disassembling\u2026";
    loading.append(spinner, text);
    this.body.append(loading);
  }

  showError(message: string): void {
    this.renderToken++;
    this.body.replaceChildren();
    const err = document.createElement("div");
    err.className = "panel-error";
    err.setAttribute("role", "alert");
    err.textContent = message;
    this.body.append(err);
  }

  showDisasm(resp: DisasmResponse): void {
    const token = ++this.renderToken;
    this.body.replaceChildren();

    const summary = document.createElement("div");
    summary.className = "panel-summary";
    summary.textContent =
      `${String(resp.instructions.length)} instructions, ${String(resp.decodedBytes)} bytes decoded` +
      (resp.truncated ? " (truncated at the 64 KiB cap)" : "");
    this.body.append(summary);

    const callsHeading = document.createElement("h3");
    callsHeading.textContent = `Outgoing calls (${String(resp.callTargets.length)})`;
    this.body.append(callsHeading);
    const calls = document.createElement("ul");
    calls.className = "call-list";
    if (resp.callTargets.length === 0) {
      const none = document.createElement("li");
      none.className = "call-none";
      none.textContent = "none";
      calls.append(none);
    }
    for (const target of resp.callTargets) {
      const li = document.createElement("li");
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "call-entry";
      const name = target.name ?? (target.isKnownFunction ? target.addr : "unknown");
      btn.textContent = `${target.addr}  ${name}`;
      if (target.isKnownFunction) {
        btn.addEventListener("click", () => {
          this.handlers.onCallClick(target.addr);
        });
      } else {
        btn.disabled = true;
        btn.title = "Not a known function";
      }
      li.append(btn);
      calls.append(li);
    }
    this.body.append(calls);

    const insnHeading = document.createElement("h3");
    insnHeading.textContent = "Instructions";
    this.body.append(insnHeading);
    const list = document.createElement("div");
    list.className = "insn-list";
    list.setAttribute("role", "list");
    this.body.append(list);

    // Large functions can have tens of thousands of rows: append in chunks across frames.
    let next = 0;
    const step = (): void => {
      if (token !== this.renderToken) return;
      const frag = document.createDocumentFragment();
      const end = Math.min(next + ROWS_PER_CHUNK, resp.instructions.length);
      for (; next < end; next++) {
        const insn = resp.instructions[next];
        if (!insn) continue;
        const row = document.createElement("div");
        row.className = "insn";
        row.setAttribute("role", "listitem");
        const addr = document.createElement("span");
        addr.className = "insn-addr";
        addr.textContent = insn.addr;
        const bytes = document.createElement("span");
        bytes.className = "insn-bytes";
        bytes.textContent = insn.bytes;
        const text = document.createElement("span");
        text.className = "insn-text";
        text.textContent = insn.text;
        row.append(addr, bytes, text);
        frag.append(row);
      }
      list.append(frag);
      if (next < resp.instructions.length) requestAnimationFrame(step);
    };
    step();
  }
}
