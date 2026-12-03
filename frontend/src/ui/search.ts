/** Search_Box: pure matching plus a small result-list UI. */
import type { FunctionRecord } from "../api";

export const MAX_SEARCH_RESULTS = 20;

export interface SearchHit {
  funcIndex: number;
  fn: FunctionRecord;
}

/**
 * Up to 20 functions whose raw name, demangled name or hex address contains `query`
 * (case-insensitive), in function order. An empty/blank query matches nothing.
 */
export function searchFunctions(query: string, functions: readonly FunctionRecord[]): SearchHit[] {
  const q = query.trim().toLowerCase();
  if (q.length === 0) return [];
  const hits: SearchHit[] = [];
  for (let i = 0; i < functions.length; i++) {
    const fn = functions[i];
    if (!fn) continue;
    if (
      fn.rawName.toLowerCase().includes(q) ||
      fn.demangledName.toLowerCase().includes(q) ||
      fn.addr.toLowerCase().includes(q)
    ) {
      hits.push({ funcIndex: i, fn });
      if (hits.length >= MAX_SEARCH_RESULTS) break;
    }
  }
  return hits;
}

export interface SearchHandlers {
  /** Fired when a result is chosen or Enter is pressed. */
  onSelect(funcIndex: number): void;
}

export interface SearchBox {
  input: HTMLInputElement;
}

export function mountSearch(
  root: HTMLElement,
  functions: readonly FunctionRecord[],
  handlers: SearchHandlers,
): SearchBox {
  const wrap = document.createElement("div");
  wrap.className = "search";

  const input = document.createElement("input");
  input.type = "search";
  input.id = "search-box";
  input.placeholder = "Search functions (name or 0x address)";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.setAttribute("aria-label", "Search functions");

  const list = document.createElement("ul");
  list.className = "search-results";
  list.setAttribute("role", "listbox");
  list.hidden = true;

  wrap.append(input, list);
  root.append(wrap);

  let hits: SearchHit[] = [];
  let active = 0;

  const label = (fn: FunctionRecord): string =>
    fn.demangledName.length > 0 ? fn.demangledName : fn.rawName;

  const choose = (hit: SearchHit): void => {
    list.hidden = true;
    handlers.onSelect(hit.funcIndex);
  };

  const render = (): void => {
    list.replaceChildren();
    list.hidden = hits.length === 0;
    hits.forEach((hit, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.className = i === active ? "active" : "";
      const name = document.createElement("span");
      name.className = "name";
      name.textContent = label(hit.fn);
      const addr = document.createElement("span");
      addr.className = "addr";
      addr.textContent = hit.fn.addr;
      li.append(name, addr);
      // mousedown fires before the input loses focus, so the list is still present.
      li.addEventListener("mousedown", (e) => {
        e.preventDefault();
        choose(hit);
      });
      list.append(li);
    });
  };

  input.addEventListener("input", () => {
    hits = searchFunctions(input.value, functions);
    active = 0;
    render();
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" && hits.length > 0) {
      e.preventDefault();
      active = (active + 1) % hits.length;
      render();
    } else if (e.key === "ArrowUp" && hits.length > 0) {
      e.preventDefault();
      active = (active - 1 + hits.length) % hits.length;
      render();
    } else if (e.key === "Enter") {
      const hit = hits[active] ?? searchFunctions(input.value, functions)[0];
      if (hit) {
        e.preventDefault();
        choose(hit);
      }
    } else if (e.key === "Escape") {
      // Closes the list only; must not reach the global Escape (deselect) handler.
      e.stopPropagation();
      list.hidden = true;
      input.blur();
    }
  });
  input.addEventListener("focus", () => {
    if (hits.length > 0) list.hidden = false;
  });
  input.addEventListener("blur", () => {
    list.hidden = true;
  });

  return { input };
}
