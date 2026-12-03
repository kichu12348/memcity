/**
 * Explain button (Tier 3). The state machine is DOM-free so it can be unit tested.
 * A request is sent ONLY from `ExplainModel.click()`, which is wired to the button's
 * click event, never automatically.
 */
import type { ExplainResponse, Hex } from "../api";
import { errorMessage } from "../api";

export const EXPLAIN_UNAVAILABLE_MESSAGE = "Set LLM_API_KEY to enable Explain";
export const EXPLAIN_LABEL = "Explain";
export const EXPLAIN_LOADING_LABEL = "Explaining\u2026";

export type ExplainState =
  | { kind: "unavailable" }
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "done"; text: string }
  | { kind: "error"; message: string };

export interface ExplainView {
  disabled: boolean;
  label: string;
  /** Status/error message shown under the button, if any. */
  message: string | null;
  /** Explanation text on success. */
  text: string | null;
  loading: boolean;
  isError: boolean;
}

export function viewFor(state: ExplainState): ExplainView {
  switch (state.kind) {
    case "unavailable":
      return {
        disabled: true,
        label: EXPLAIN_LABEL,
        message: EXPLAIN_UNAVAILABLE_MESSAGE,
        text: null,
        loading: false,
        isError: false,
      };
    case "idle":
      return { disabled: false, label: EXPLAIN_LABEL, message: null, text: null, loading: false, isError: false };
    case "loading":
      return {
        disabled: true,
        label: EXPLAIN_LOADING_LABEL,
        message: "Asking the LLM\u2026",
        text: null,
        loading: true,
        isError: false,
      };
    case "done":
      return { disabled: false, label: EXPLAIN_LABEL, message: null, text: state.text, loading: false, isError: false };
    case "error":
      return {
        disabled: false,
        label: EXPLAIN_LABEL,
        message: state.message,
        text: null,
        loading: false,
        isError: true,
      };
  }
}

export type ExplainRequest = (addr: Hex) => Promise<ExplainResponse>;

export class ExplainModel {
  private current: ExplainState;
  private addr: Hex | null = null;
  private generation = 0;
  private readonly listeners: ((s: ExplainState) => void)[] = [];

  constructor(
    private readonly llmAvailable: boolean,
    private readonly request: ExplainRequest,
  ) {
    this.current = llmAvailable ? { kind: "idle" } : { kind: "unavailable" };
  }

  get state(): ExplainState {
    return this.current;
  }

  subscribe(listener: (s: ExplainState) => void): void {
    this.listeners.push(listener);
  }

  /** A different function was selected (or none): back to the initial state, drop pending results. */
  reset(addr: Hex | null): void {
    this.generation++;
    this.addr = addr;
    this.set(this.llmAvailable ? { kind: "idle" } : { kind: "unavailable" });
  }

  /** Handles a user click on the Explain button. No-op when disabled. */
  async click(): Promise<void> {
    const addr = this.addr;
    if (addr === null || this.current.kind === "unavailable" || this.current.kind === "loading") return;
    const gen = ++this.generation;
    this.set({ kind: "loading" });
    try {
      const res = await this.request(addr);
      if (gen === this.generation) this.set({ kind: "done", text: res.text });
    } catch (err) {
      if (gen === this.generation) this.set({ kind: "error", message: errorMessage(err) });
    }
  }

  private set(state: ExplainState): void {
    this.current = state;
    for (const l of this.listeners) l(state);
  }
}

/** Mounts the button and result area into `root`. Returns the root element it created. */
export function mountExplainButton(root: HTMLElement, model: ExplainModel): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "explain";

  const button = document.createElement("button");
  button.type = "button";
  button.className = "explain-button";
  button.addEventListener("click", () => {
    void model.click();
  });

  const message = document.createElement("div");
  message.className = "explain-message";
  const text = document.createElement("pre");
  text.className = "explain-text";

  wrap.append(button, message, text);
  root.append(wrap);

  const render = (state: ExplainState): void => {
    const v = viewFor(state);
    button.disabled = v.disabled;
    button.textContent = v.label;
    button.classList.toggle("loading", v.loading);
    message.textContent = v.message ?? "";
    message.hidden = v.message === null;
    message.classList.toggle("error", v.isError);
    text.textContent = v.text ?? "";
    text.hidden = v.text === null;
  };
  model.subscribe(render);
  render(model.state);
  return wrap;
}
