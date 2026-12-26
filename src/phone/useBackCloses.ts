import { onBackButtonPress } from "@tauri-apps/api/app";
import { useEffect } from "react";

/** While a dialog is up, the phone's back button closes it and leaves the screen alone. */
export function useBackCloses(open: boolean) {
  useEffect(() => {
    if (!open) return;
    const listening = onBackButtonPress(() => {
      // The dialog decides, as it may be busy and stay.
      document.querySelector("dialog[open]")?.dispatchEvent(new Event("cancel", { cancelable: true }));
    });
    return () => void listening.then((listener) => listener.unregister());
  }, [open]);
}
