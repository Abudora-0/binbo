import { useEffect, useRef } from "react";
import { identifyAccount, type Account } from "./api/rclone";

/**
 * Fills in the address of drives added before Binbo showed it, or while the service
 * could not be reached. Each drive is asked about once per launch.
 */
export function useEmails(accounts: Account[], ready: boolean, onFound: () => void) {
  const asked = useRef(new Set<number>());

  useEffect(() => {
    if (!ready) return;
    for (const { id, email, provider } of accounts) {
      if (email || provider === "combined" || asked.current.has(id)) continue;
      asked.current.add(id);
      // The backend logs why. The drive just goes without the label for now.
      identifyAccount(id).then(onFound, () => {});
    }
  }, [accounts, ready, onFound]);
}
