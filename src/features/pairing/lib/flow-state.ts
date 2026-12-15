import type { ActiveFlow, IntendedRole, ViewMode } from "./view-model";

/** Where the user is in the pairing dialog, apart from what the backend reports. */
export type FlowState = {
  viewMode: ViewMode;
  /** Whether a link code step has started (for the diagnostics log). */
  activeFlow: ActiveFlow;
  /**
   * The role chosen in step 1. It decides how the devices connect (the sender shows the link code,
   * the receiver types it) and is applied automatically once they do.
   */
  intendedRole: IntendedRole | null;
};

export const INITIAL_FLOW: FlowState = { viewMode: "select-role", activeFlow: null, intendedRole: null };

export type FlowAction =
  | { type: "choose-role"; role: IntendedRole }
  /** Go to a view; `flow`, when given, also sets (or with null, clears) the connection method. */
  | { type: "show"; view: ViewMode; flow?: ActiveFlow }
  | { type: "reset" };

export function flowReducer(state: FlowState, action: FlowAction): FlowState {
  switch (action.type) {
    case "choose-role":
      // The view changes once the Wi-Fi check lets the code step start (`PairingModal`).
      return { ...state, intendedRole: action.role };
    case "show":
      return { ...state, viewMode: action.view, activeFlow: action.flow === undefined ? state.activeFlow : action.flow };
    case "reset":
      return INITIAL_FLOW;
  }
}
