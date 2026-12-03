import { describe, expect, test } from "bun:test";
import type { FunctionRecord } from "../api";
import { MAX_SEARCH_RESULTS, searchFunctions } from "./search";

function fn(i: number, rawName: string, demangledName: string = rawName): FunctionRecord {
  return {
    addr: `0x${(0x401000 + i * 0x10).toString(16)}`,
    size: "0x10",
    rawName,
    demangledName,
    sectionIndex: 0,
    role: "function",
    entropy: 3,
    source: "symbol",
  };
}

const sample: FunctionRecord[] = [
  fn(0, "main"),
  fn(1, "_ZN4core3fmt5Write9write_fmt17h0123456789abcdefE", "core::fmt::Write::write_fmt"),
  fn(2, "_ZN3foo3barEv", "foo::bar()"),
  fn(3, "sub_401030"),
];

describe("searchFunctions", () => {
  test("matches the raw name, case-insensitively", () => {
    expect(searchFunctions("MAIN", sample).map((h) => h.funcIndex)).toEqual([0]);
  });

  test("matches the demangled name", () => {
    expect(searchFunctions("Write_Fmt", sample).map((h) => h.funcIndex)).toEqual([1]);
    expect(searchFunctions("foo::BAR", sample).map((h) => h.funcIndex)).toEqual([2]);
  });

  test("matches the hex address with or without the 0x prefix", () => {
    expect(searchFunctions("0x401020", sample).map((h) => h.funcIndex)).toEqual([2]);
    expect(searchFunctions("401030", sample).map((h) => h.funcIndex)).toContain(3);
    expect(searchFunctions("0X401010", sample).map((h) => h.funcIndex)).toEqual([1]);
  });

  test("an empty or blank query yields nothing", () => {
    expect(searchFunctions("", sample)).toEqual([]);
    expect(searchFunctions("   ", sample)).toEqual([]);
  });

  test("returns at most 20 results, in function order", () => {
    const many = Array.from({ length: 100 }, (_, i) => fn(i, `handler_${String(i)}`));
    const hits = searchFunctions("handler", many);
    expect(hits.length).toBe(MAX_SEARCH_RESULTS);
    expect(MAX_SEARCH_RESULTS).toBe(20);
    expect(hits.map((h) => h.funcIndex)).toEqual(Array.from({ length: 20 }, (_, i) => i));
  });

  test("hits carry the record and its index", () => {
    const hit = searchFunctions("sub_", sample)[0];
    expect(hit?.funcIndex).toBe(3);
    expect(hit?.fn).toBe(sample[3]);
  });
});
