import type { ComponentType, SVGProps } from "react";
import type { HintKind } from "../lib/storage";
import { ArrowDownIcon, CloseIcon, HandIcon } from "./icons";

const HINT_CONFIG: Record<
  HintKind,
  { icon: ComponentType<SVGProps<SVGSVGElement>>; text: string; dismissLabel: string }
> = {
  reorder: {
    icon: HandIcon,
    text: "Press & drag a card below or in the sidebar to reorder",
    dismissLabel: "Dismiss reorder hint",
  },
  "pull-refresh": {
    icon: ArrowDownIcon,
    text: "Pull down on the screen to refresh data",
    dismissLabel: "Dismiss pull-to-refresh hint",
  },
};

/** The banner of an onboarding hint (`useSessionHint`), with its leading icon and dismiss button. */
export function HintBanner({ kind, onDismiss }: { kind: HintKind; onDismiss: () => void }) {
  const { icon: Icon, text, dismissLabel } = HINT_CONFIG[kind];
  return (
    <div className={`${kind}-hint-banner`} role="note">
      <Icon className="hint-banner-icon" />
      <span>{text}</span>
      <button type="button" className={`${kind}-hint-dismiss`} onClick={onDismiss} aria-label={dismissLabel}>
        <CloseIcon />
      </button>
    </div>
  );
}
