import { describe, expect, it } from "vitest";
import { defaultFormat, formatValue } from "./format";

describe("formatValue", () => {
  it("uses unit decimals and symbols", () => {
    expect(formatValue(1.04412, "Volt", "Voltage", defaultFormat)).toBe("1.044 V");
    expect(formatValue(1726.34, "Rpm", "Fan", defaultFormat)).toBe("1726 RPM");
    expect(formatValue(9252, "Count", "Other", defaultFormat)).toBe("9252");
  });
  it("converts to fahrenheit and clamps load", () => {
    expect(formatValue(50, "Celsius", "Temperature", { ...defaultFormat, fahrenheit: true })).toBe("122.0 °F");
    expect(formatValue(103.2, "Percent", "Load", { ...defaultFormat, clampLoad: true })).toBe("100.0 %");
    expect(formatValue(103.2, "Percent", "Other", { ...defaultFormat, clampLoad: true })).toBe("103.2 %");
  });
  it("shows nothing for missing values", () => {
    expect(formatValue(null, "Watt", "Power", defaultFormat)).toBe("");
  });
});
