// Runs before first paint (loaded synchronously from index.html) so the page has the background of
// the saved theme from the start. The accent color needs nothing here: the page is empty until
// `main.tsx` runs, and that sets the accent (`initTheme`) before it renders anything. Keep the
// storage key and the rules in sync with src/shared/lib/theme.ts.
(function () {
  var pref = "dark";
  try {
    var saved = window.localStorage.getItem("ai-usage-tracker:theme");
    if (saved === "dark" || saved === "oled" || saved === "light" || saved === "system") pref = saved;
  } catch (e) {}
  var light =
    pref === "light" ||
    (pref === "system" && window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches);
  document.documentElement.setAttribute("data-theme", light ? "light" : pref === "oled" ? "oled" : "dark");
})();
