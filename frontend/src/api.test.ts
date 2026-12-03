import { describe, expect, test } from "bun:test";
import {
  ApiError,
  disasmPath,
  errorBodyMessage,
  explainPath,
  fetchCity,
  fetchDisasm,
  formatHex,
  parseHex,
  postExplain,
  sizeBytes,
} from "./api";
import type { FetchLike } from "./api";

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

describe("hex helpers", () => {
  test("parse and format round-trip lowercase 0x strings", () => {
    expect(parseHex("0x140001000")).toBe(0x140001000n);
    expect(formatHex(0x140001000n)).toBe("0x140001000");
    expect(sizeBytes("0x400")).toBe(1024);
  });

  test("rejects malformed values", () => {
    expect(() => parseHex("140001000")).toThrow();
    expect(() => parseHex("0XABC")).toThrow();
    expect(sizeBytes("nope")).toBe(0);
  });
});

describe("Error_Body", () => {
  test("extracts the message", () => {
    expect(errorBodyMessage({ error: { code: "no_bytes", message: "no bytes on disk" } })).toBe("no bytes on disk");
    expect(errorBodyMessage({ nope: 1 })).toBeUndefined();
  });

  test("client surfaces the Error_Body message in ApiError", async () => {
    const f: FetchLike = () =>
      Promise.resolve(jsonResponse({ error: { code: "unknown_function", message: "no such function" } }, 404));
    const err = await fetchDisasm("0x1", f).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect((err as ApiError).message).toBe("no such function");
    expect((err as ApiError).status).toBe(404);
  });
});

describe("requests", () => {
  test("paths follow the contract", () => {
    expect(disasmPath("0x401000")).toBe("/api/function/0x401000/disasm");
    expect(explainPath("0x401000")).toBe("/api/function/0x401000/explain");
  });

  test("explain is a POST", async () => {
    const seen: { path: string; method: string | undefined }[] = [];
    const f: FetchLike = (path, init) => {
      seen.push({ path, method: init?.method });
      return Promise.resolve(jsonResponse({ addr: "0x1", text: "hi", cached: false }));
    };
    const r = await postExplain("0x1", f);
    expect(r.text).toBe("hi");
    expect(seen).toEqual([{ path: "/api/function/0x1/explain", method: "POST" }]);
  });

  test("fetchCity rejects an unexpected shape", async () => {
    const f: FetchLike = () => Promise.resolve(jsonResponse({ hello: "world" }));
    const err = await fetchCity(f).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
  });
});
