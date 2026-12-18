import "../styles/tokens.css";
import "../styles/theme-palette.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { StartupGate } from "../features/startup/StartupGate";
import { LEGACY_STORAGE, storageKeys, storageRemove } from "../shared/lib/storage";
import { initTheme } from "../shared/lib/theme";
import { watchKeyboardModality } from "../shared/lib/keyboard-modality";
import "../styles/base.css";
import "../styles/shell-patches.css";
import "../styles/obsidian-dashboard.css";
import "../styles/ui-refinements.css";
import "../styles/dashboard-reorder.css";
import "../styles/modal-close.css";
import "../styles/account-card-responsive.css";
import "../styles/sidebar-list.css";

initTheme();
watchKeyboardModality();

// One-time removal of keys older versions wrote: account emails, the collapsed Advanced state and
// the Legacy Features switch.
storageRemove(LEGACY_STORAGE.opencodeAccountEmails);
for (const key of storageKeys(LEGACY_STORAGE.accountEmailPrefix)) storageRemove(key);
storageRemove(LEGACY_STORAGE.settingsAdvancedOpen);
storageRemove(LEGACY_STORAGE.syncOtherWays);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <StartupGate>
      <App />
    </StartupGate>
  </StrictMode>,
);

