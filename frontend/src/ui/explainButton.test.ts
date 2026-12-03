import { describe, expect, test } from "bun:test";
import type { ExplainResponse } from "../api";
import { ApiError } from "../api";
import type { ExplainState } from "./explainButton";
import { EXPLAIN_UNAVAILABLE_MESSAGE, ExplainModel, viewFor } from "./explainButton";

interface Deferred {
  promise: Promise<ExplainResponse>;
  resolve(v: ExplainResponse): void;
  reject(e: unknown): void;
}

function deferred(): Deferred {
  let resolve: (v: ExplainResponse) => void = () => undefined;
  let reject: (e: unknown) => void = () => undefined;
  const promise = new Promise<ExplainResponse>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("Explain button states", () => {
  test("disabled with the exact message while llmAvailable is false", async () => {
    let calls = 0;
    const m = new ExplainModel(false, () => {
      calls++;
      return Promise.reject(new Error("must not be called"));
    });
    m.reset("0x1000");
    const v = viewFor(m.state);
    expect(v.disabled).toBe(true);
    expect(v.message).toBe("Set LLM_API_KEY to enable Explain");
    expect(EXPLAIN_UNAVAILABLE_MESSAGE).toBe("Set LLM_API_KEY to enable Explain");
    await m.click();
    expect(calls).toBe(0);
    expect(m.state.kind).toBe("unavailable");
  });

  test("no request is made until the button is clicked", () => {
    let calls = 0;
    const m = new ExplainModel(true, () => {
      calls++;
      return Promise.resolve({ addr: "0x1000", text: "x", cached: false });
    });
    m.reset("0x1000");
    expect(calls).toBe(0);
    expect(viewFor(m.state).disabled).toBe(false);
  });

  test("loading state disables the button, then success shows the text", async () => {
    const d = deferred();
    const requested: string[] = [];
    const m = new ExplainModel(true, (addr) => {
      requested.push(addr);
      return d.promise;
    });
    m.reset("0x401000");
    const states: ExplainState["kind"][] = [];
    m.subscribe((s) => states.push(s.kind));

    const first = m.click();
    expect(m.state.kind).toBe("loading");
    expect(viewFor(m.state).disabled).toBe(true);
    expect(viewFor(m.state).loading).toBe(true);

    // a second click while pending sends nothing
    await m.click();
    expect(requested).toEqual(["0x401000"]);

    d.resolve({ addr: "0x401000", text: "This function adds two numbers.", cached: false });
    await first;
    expect(m.state).toEqual({ kind: "done", text: "This function adds two numbers." });
    expect(viewFor(m.state).text).toBe("This function adds two numbers.");
    expect(viewFor(m.state).disabled).toBe(false);
    expect(states).toEqual(["loading", "done"]);
  });

  test("failure shows the Error_Body message and re-enables the button", async () => {
    const m = new ExplainModel(true, () =>
      Promise.reject(new ApiError("/api/function/0x1/explain", 502, "llm_failed", "upstream timed out")),
    );
    m.reset("0x1");
    await m.click();
    expect(m.state).toEqual({ kind: "error", message: "upstream timed out" });
    const v = viewFor(m.state);
    expect(v.disabled).toBe(false);
    expect(v.message).toBe("upstream timed out");
    expect(v.isError).toBe(true);
  });

  test("a result for a previously selected function is discarded", async () => {
    const d = deferred();
    const m = new ExplainModel(true, () => d.promise);
    m.reset("0x1");
    const pending = m.click();
    m.reset("0x2");
    d.resolve({ addr: "0x1", text: "stale", cached: false });
    await pending;
    expect(m.state.kind).toBe("idle");
  });
});
