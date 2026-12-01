import { describe, expect, it } from "vitest";
import { defaultModel, hasAiKey, providerOf } from "./providers";
import type { Bootstrap } from "./types";

const boot = {
  settings: { model: "gpt-6.1-terra" },
  hasOpenaiKey: true,
  hasAnthropicKey: false,
  models: [
    { id: "gpt-6.1-terra", label: "", provider: "openai" },
    { id: "gpt-6-luna", label: "", provider: "openai" },
    { id: "claude-opus-5-5", label: "", provider: "anthropic" },
  ],
} as unknown as Bootstrap;

describe("providers", () => {
  it("infers the provider from the model id", () => {
    expect(providerOf("gpt-6.2-sol")).toBe("openai");
    expect(providerOf("claude-haiku-5-5")).toBe("anthropic");
  });
  it("picks the first listed model as the provider default", () => {
    expect(defaultModel(boot, "openai")).toBe("gpt-6.1-terra");
    expect(defaultModel(boot, "anthropic")).toBe("claude-opus-5-5");
  });
  it("checks the matching key", () => {
    expect(hasAiKey(boot, "openai")).toBe(true);
    expect(hasAiKey(boot, "anthropic")).toBe(false);
  });
});
