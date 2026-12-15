import "../styles/tokens.css";
import "../styles/theme-palette.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { StartupGate } from "../features/startup/StartupGate";
import { LEGACY_STORAGE, storageKeys, storageRemove } from "../shared/lib/storage";
import { initTheme } from "../shared/lib/theme";
import "../styles/base.css";
import "../styles/shell-patches.css";
import "../styles/obsidian-dashboard.css";
import "../styles/ui-refinements.css";
import "../styles/dashboard-reorder.css";
import "../styles/modal-close.css";
import "../styles/account-card-responsive.css";
import "../styles/sidebar-list.css";

initTheme();

// One-time removal of legacy localStorage account emails and collapsed Advanced state.
storageRemove(LEGACY_STORAGE.opencodeAccountEmails);
for (const key of storageKeys(LEGACY_STORAGE.accountEmailPrefix)) storageRemove(key);
storageRemove(LEGACY_STORAGE.settingsAdvancedOpen);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <StartupGate>
      <App />
    </StartupGate>
  </StrictMode>,
);

