import { useEffect, useState } from "react";

export type Theme = "light" | "dark";

// Moves into app settings, with a System choice, in the settings milestone.
const STORAGE_KEY = "binbo.theme";
const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

export function useTheme() {
  const [chosen, setChosen] = useState(() => localStorage.getItem(STORAGE_KEY) as Theme | null);
  const [systemDark, setSystemDark] = useState(darkQuery.matches);

  useEffect(() => {
    const follow = (event: MediaQueryListEvent) => setSystemDark(event.matches);
    darkQuery.addEventListener("change", follow);
    return () => darkQuery.removeEventListener("change", follow);
  }, []);

  const theme: Theme = chosen ?? (systemDark ? "dark" : "light");

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const toggle = () => {
    const next: Theme = theme === "dark" ? "light" : "dark";
    localStorage.setItem(STORAGE_KEY, next);
    setChosen(next);
  };

  return { theme, toggle };
}
