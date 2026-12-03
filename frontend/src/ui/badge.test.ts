import { describe, expect, test } from "bun:test";
import { functionsBadge } from "./badge";

describe("functions badge", () => {
  test("says how many of the functions are shown", () => {
    expect(functionsBadge(25000, 61204)).toBe("Showing top 25,000 of 61,204 functions");
  });
  test("is absent when every function is drawn", () => {
    expect(functionsBadge(1200, 1200)).toBeUndefined();
    expect(functionsBadge(0, 0)).toBeUndefined();
  });
});