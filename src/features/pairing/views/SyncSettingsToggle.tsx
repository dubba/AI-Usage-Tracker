import { useId } from "react";
import { SettingsToggleRow } from "../../settings/SettingsToggleRow";

/**
 * The receiver's choice, asked where it adds the accounts: whether to take the settings and layout
 * the other device sends along with them.
 */
export function SyncSettingsToggle({
  checked,
  disabled,
  onChange,
}: {
  checked: boolean;
  disabled?: boolean;
  onChange: (accept: boolean) => void;
}) {
  const labelId = useId();
  return (
    <SettingsToggleRow
      className="pairing-settings-toggle"
      checked={checked}
      labelledBy={labelId}
      disabled={disabled}
      onChange={onChange}
    >
      <div className="pairing-settings-toggle-text">
        <strong id={labelId}>Also sync settings and layout</strong>
        <small>Includes appearance, refresh intervals, alerts, and card order.</small>
      </div>
    </SettingsToggleRow>
  );
}
