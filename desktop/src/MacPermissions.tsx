import { invoke } from "@tauri-apps/api/core";
import { Check } from "lucide-react";
import type { Permissions } from "./api";

const ROWS = [
  {
    kind: "microphone",
    title: "Microphone",
    why: "To hear you when you dictate or record a meeting.",
  },
  {
    kind: "accessibility",
    title: "Accessibility",
    why: "To put your words into the app you're using. Without it, WhisperLM copies them and you press Command + V.",
  },
  {
    kind: "screen",
    title: "Screen & system audio recording",
    why: "For meetings: the other people's voices and the screen video. Quit WhisperLM and open it again after you turn it on.",
  },
] as const;

/** What macOS asks people to allow by hand. `only` shows a single row. */
export function MacPermissions({
  state,
  only,
}: {
  state: Permissions;
  only?: (typeof ROWS)[number]["kind"];
}) {
  return (
    <>
      {!only && <h2>What your Mac needs to allow</h2>}
      {ROWS.filter((r) => !only || r.kind === only).map((r) => {
        const on =
          r.kind === "microphone"
            ? state.microphone === "granted"
            : state[r.kind];
        return (
          <section className={"choice " + (on ? "selected" : "")} key={r.kind}>
            <div>
              <strong>{r.title}</strong>
              <p>{r.why}</p>
            </div>
            <button
              disabled={on}
              onClick={() =>
                invoke("request_permission", { kind: r.kind }).catch(() => {})
              }
            >
              {on ? (
                <>
                  <Check /> Allowed
                </>
              ) : (
                "Allow"
              )}
            </button>
          </section>
        );
      })}
    </>
  );
}
