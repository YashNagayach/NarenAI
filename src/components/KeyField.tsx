import { useState } from "react";
import { backend, errorText, openExternal } from "../lib/api";
import type { Provider } from "../lib/types";
import { Check } from "./icons";

const INFO: Record<Provider, { name: string; role: string; url: string; host: string; placeholder: string }> = {
  openai: {
    name: "OpenAI",
    role: "Writes your answers with GPT",
    url: "https://platform.openai.com/api-keys",
    host: "platform.openai.com",
    placeholder: "sk-…",
  },
  anthropic: {
    name: "Anthropic",
    role: "Writes your answers with Claude",
    url: "https://console.anthropic.com/settings/keys",
    host: "console.anthropic.com",
    placeholder: "sk-ant-…",
  },
  deepgram: {
    name: "Deepgram",
    role: "Transcribes the call in real time",
    url: "https://console.deepgram.com/",
    host: "console.deepgram.com",
    placeholder: "Paste your Deepgram API key",
  },
};

export function KeyField({
  provider,
  saved,
  onSaved,
}: {
  provider: Provider;
  saved: boolean;
  onSaved: (warning: string | null) => void;
}) {
  const info = INFO[provider];
  const [editing, setEditing] = useState(!saved);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    if (!value.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      const warning = await backend.saveKey(provider, value);
      setValue("");
      setEditing(false);
      onSaved(warning);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className={`keyfield ${saved && !editing ? "is-saved" : ""}`}>
      <div className="keyfield-head">
        <div>
          <div className="keyfield-name">{info.name}</div>
          <div className="keyfield-role">{info.role}</div>
        </div>
        {saved && !editing ? (
          <span className="saved-badge">
            <Check width={13} height={13} /> Connected
          </span>
        ) : (
          <button type="button" className="link" onClick={() => void openExternal(info.url)} title={`Open ${info.host} in your browser to create a key`}>
            Get a key ↗
          </button>
        )}
      </div>

      {editing ? (
        <form
          className="keyfield-row"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          <input
            type="password"
            autoComplete="off"
            spellCheck={false}
            placeholder={info.placeholder}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            aria-label={`${info.name} API key`}
            aria-invalid={!!error}
          />
          <button className="primary small" disabled={!value.trim() || busy} title="Check this key and save it in your system keychain">
            {busy ? "Checking…" : "Connect"}
          </button>
          {saved && (
            <button type="button" className="ghost small" onClick={() => setEditing(false)} title="Keep the key you already have">
              Cancel
            </button>
          )}
        </form>
      ) : (
        <button type="button" className="link subtle" onClick={() => setEditing(true)} title={`Paste a different ${info.name} key`}>
          Replace key
        </button>
      )}
      {error && <p className="field-error">{error}</p>}
      {editing && !error && <p className="field-hint">Stored in your system keychain. Create one at {info.host}.</p>}
    </div>
  );
}
