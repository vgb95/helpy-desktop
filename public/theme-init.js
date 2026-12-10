(function () {
  try {
    var raw = window.localStorage.getItem("helpy_theme");
    var isDark = true;
    if (raw === "light") {
      isDark = false;
    } else if (raw === "system") {
      isDark =
        typeof window.matchMedia === "function"
          ? window.matchMedia("(prefers-color-scheme: dark)").matches
          : true;
    }
    if (isDark) {
      document.documentElement.classList.add("dark");
    } else {
      document.documentElement.classList.remove("dark");
    }
  } catch (_err) {
    document.documentElement.classList.add("dark");
  }
})();
