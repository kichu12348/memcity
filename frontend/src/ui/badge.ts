/** Non-blocking HUD messages: the "top N of M functions" badge and street kit notices. */

/** `Showing top 25,000 of 61,204 functions`, or `undefined` when everything is shown. */
export function functionsBadge(shown: number, total: number): string | undefined {
  if (total <= shown) return undefined;
  const fmt = (n: number): string => n.toLocaleString("en-US");
  return `Showing top ${fmt(shown)} of ${fmt(total)} functions`;
}

export function mountBadge(root: HTMLElement, shown: number, total: number): HTMLElement | undefined {
  const text = functionsBadge(shown, total);
  if (text === undefined) return undefined;
  const el = document.createElement("div");
  el.className = "badge";
  el.id = "functions-badge";
  el.textContent = text;
  el.title = "The largest functions by size are drawn so the city stays smooth.";
  root.append(el);
  return el;
}

/** One line per notice; each names the manifest that lacks an asset. */
export function mountNotices(root: HTMLElement, notices: readonly string[]): HTMLElement | undefined {
  if (notices.length === 0) return undefined;
  const el = document.createElement("ul");
  el.className = "notices";
  el.setAttribute("role", "note");
  for (const n of notices) {
    const li = document.createElement("li");
    li.textContent = n;
    el.append(li);
  }
  root.append(el);
  return el;
}