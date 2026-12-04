import { useEffect, useState } from "react";
import type { ThemeChoice } from "./api/rclone";

export type Theme = "light" | "dark";

const STORAGE_KEY = "binbo.theme";
const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

/** Applies the chosen theme to the page and says which one that came out as. */
export function useTheme(choice: ThemeChoice | undefined): Theme {
  // The last choice, so the window does not flash while preferences load.
  const [remembered] = useState(() => localStorage.getItem(STORAGE_KEY) as ThemeChoice | null);
  const [systemDark, setSystemDark] = useState(darkQuery.matches);

  useEffect(() => {
    const follow = (event: MediaQueryListEvent) => setSystemDark(event.matches);
    darkQuery.addEventListener("change", follow);
    return () => darkQuery.removeEventListener("change", follow);
  }, []);

  const wanted = choice ?? remembered ?? "system";
  const theme: Theme = wanted === "system" ? (systemDark ? "dark" : "light") : wanted;

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
  useEffect(() => {
    if (choice) localStorage.setItem(STORAGE_KEY, choice);
  }, [choice]);

  return theme;
}
