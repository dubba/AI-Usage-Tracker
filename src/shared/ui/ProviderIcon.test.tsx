// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { mount } from "../../test-utils/react";
import { ProviderIcon } from "./ProviderIcon";

describe("ProviderIcon", () => {
  it("uses the official Antigravity mark and keeps the Google G for AI Studio", () => {
    mount(
      <>
        <ProviderIcon provider="antigravity" />
        <ProviderIcon provider="google_ai_studio" />
      </>,
    );
    const img = document.querySelector("img");
    expect(img).not.toBeNull();
    expect(img!.alt).toBe("Antigravity");
    expect(img!.getAttribute("src")).toBeTruthy();
    expect(img!.getAttribute("draggable")).toBe("false");
    const svgs = document.querySelectorAll("svg");
    expect(svgs).toHaveLength(1);
    expect(svgs[0]!.getAttribute("aria-label")).toBe("Google");
  });
});
