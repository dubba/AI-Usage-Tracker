import { ShieldIcon } from "../../../shared/ui/icons";
import type { IntendedRole } from "../lib/view-model";
import { RoleCards } from "./RoleCards";

/** Step 1: send or receive. Whether to take the other device's settings is asked when adding its accounts. */
export function RoleSelectView({ onChoose }: { onChoose: (role: IntendedRole) => void }) {
  return (
    <div className="pairing-role-selection-view">
      <RoleCards onChoose={onChoose} />
    </div>
  );
}

/** The reassurance in step 1's footer, beside Cancel: muted text, not a control. */
export function SecurityNote() {
  return (
    <div className="pairing-security-note">
      <ShieldIcon />
      <span>End-to-end encrypted device sync</span>
    </div>
  );
}
