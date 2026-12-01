import type { AiProvider, Bootstrap } from "./types";

export const AI_PROVIDERS: Array<{ id: AiProvider; name: string; blurb: string }> = [
  { id: "openai", name: "OpenAI", blurb: "GPT models" },
  { id: "anthropic", name: "Anthropic", blurb: "Claude models" },
];

export function providerOf(model: string): AiProvider {
  return model.startsWith("claude") ? "anthropic" : "openai";
}

export function providerName(p: AiProvider): string {
  return p === "openai" ? "OpenAI" : "Anthropic";
}

/** First (recommended) model for a provider. */
export function defaultModel(boot: Bootstrap, p: AiProvider): string {
  return boot.models.find((m) => m.provider === p)?.id ?? boot.settings.model;
}

export function hasAiKey(boot: Bootstrap, p: AiProvider): boolean {
  return p === "openai" ? boot.hasOpenaiKey : boot.hasAnthropicKey;
}
