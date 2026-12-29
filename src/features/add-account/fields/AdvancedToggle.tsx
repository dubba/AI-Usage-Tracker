import type { FieldsProps } from "./types";

/** Switches between a provider's automatic sign-in and pasting session details by hand. */
export function AdvancedToggle({ draft, update, setError, busy }: FieldsProps) {
  if (busy) return null;
  return (
    <button
      type="button"
      className="advanced-connection-toggle"
      onClick={() => {
        update({ advancedManual: !draft.advancedManual });
        setError(null);
      }}
    >
      {draft.advancedManual ? "Use Automatic Sign-In Instead" : "Advanced Manual Connection"}
    </button>
  );
}
