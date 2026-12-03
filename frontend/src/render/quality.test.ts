import { describe, expect, test } from "bun:test";
import type { Quality, QualityTarget, StorageLike } from "./quality";
import {
  DEFAULT_QUALITY,
  QUALITY_PRESETS,
  QUALITY_STORAGE_KEY,
  QualityController,
  applyQuality,
  loadQuality,
  saveQuality,
} from "./quality";

class MemoryStorage implements StorageLike {
  readonly data = new Map<string, string>();
  getItem(key: string): string | null {
    return this.data.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.data.set(key, value);
  }
}

class FakeTarget implements QualityTarget {
  bloom = false;
  shadows = false;
  calls: string[] = [];
  setBloom(enabled: boolean): void {
    this.bloom = enabled;
    this.calls.push(`bloom:${String(enabled)}`);
  }
  setShadows(enabled: boolean): void {
    this.shadows = enabled;
    this.calls.push(`shadows:${String(enabled)}`);
  }
}

describe("quality presets", () => {
  test("High = bloom + shadows, Low = bloom only, Off = neither", () => {
    expect(QUALITY_PRESETS.High).toEqual({ bloom: true, shadows: true });
    expect(QUALITY_PRESETS.Low).toEqual({ bloom: true, shadows: false });
    expect(QUALITY_PRESETS.Off).toEqual({ bloom: false, shadows: false });
  });

  test("applyQuality sets the target flags", () => {
    const t = new FakeTarget();
    applyQuality(t, "Low");
    expect([t.bloom, t.shadows]).toEqual([true, false]);
    applyQuality(t, "Off");
    expect([t.bloom, t.shadows]).toEqual([false, false]);
    applyQuality(t, "High");
    expect([t.bloom, t.shadows]).toEqual([true, true]);
  });
});

describe("quality persistence", () => {
  test("defaults to High when nothing or garbage is stored", () => {
    const s = new MemoryStorage();
    expect(loadQuality(s)).toBe(DEFAULT_QUALITY);
    s.setItem(QUALITY_STORAGE_KEY, "Ultra");
    expect(loadQuality(s)).toBe(DEFAULT_QUALITY);
    expect(loadQuality(undefined)).toBe(DEFAULT_QUALITY);
  });

  test("save then load round-trips every level", () => {
    for (const q of ["High", "Low", "Off"] as const satisfies readonly Quality[]) {
      const s = new MemoryStorage();
      saveQuality(s, q);
      expect(s.data.get(QUALITY_STORAGE_KEY)).toBe(q);
      expect(loadQuality(s)).toBe(q);
    }
  });

  test("a throwing storage never breaks the setting", () => {
    const broken: StorageLike = {
      getItem: () => {
        throw new Error("denied");
      },
      setItem: () => {
        throw new Error("denied");
      },
    };
    expect(loadQuality(broken)).toBe(DEFAULT_QUALITY);
    expect(() => {
      saveQuality(broken, "Off");
    }).not.toThrow();
  });
});

describe("QualityController", () => {
  test("applies the stored level at startup", () => {
    const s = new MemoryStorage();
    saveQuality(s, "Off");
    const t = new FakeTarget();
    const c = new QualityController(t, s);
    expect(c.quality).toBe("Off");
    expect([t.bloom, t.shadows]).toEqual([false, false]);
  });

  test("switches live, persists and notifies without a reload", () => {
    const s = new MemoryStorage();
    const t = new FakeTarget();
    const c = new QualityController(t, s);
    const seen: Quality[] = [];
    c.onChange((q) => seen.push(q));
    expect([t.bloom, t.shadows]).toEqual([true, true]);
    c.set("Low");
    expect([t.bloom, t.shadows]).toEqual([true, false]);
    expect(s.data.get(QUALITY_STORAGE_KEY)).toBe("Low");
    c.set("Off");
    expect([t.bloom, t.shadows]).toEqual([false, false]);
    expect(s.data.get(QUALITY_STORAGE_KEY)).toBe("Off");
    expect(seen).toEqual(["Low", "Off"]);
  });
});
