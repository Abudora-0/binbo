import { useCallback, useEffect, useRef, useState } from "react";
import { signInLink, type Provider } from "./api/rclone";

/** Which account a sign-in is for, or null while adding a new one. */
export type SignInTarget = number | null;

/**
 * The one sign-in that can be under way. It lives above the screens, so
 * leaving the Drives screen does not lose it.
 */
export function useSignIn() {
  const [pending, setPending] = useState<{ target: SignInTarget; provider: Provider } | null>(null);
  const [link, setLink] = useState<string | null>(null);
  const [failure, setFailure] = useState<{ target: SignInTarget; message: string } | null>(null);
  const busy = useRef(false);

  useEffect(() => {
    if (!pending) return;
    const timer = setInterval(() => !document.hidden && void signInLink().then(setLink), 1000);
    return () => {
      clearInterval(timer);
      setLink(null);
    };
  }, [pending]);

  /** Resolves to whether the sign-in went through. */
  const run = useCallback(async (target: SignInTarget, provider: Provider, work: () => Promise<unknown>) => {
    if (busy.current) return false;
    busy.current = true;
    setPending({ target, provider });
    setFailure(null);
    try {
      await work();
      return true;
    } catch (reason) {
      setFailure({ target, message: String(reason) });
      return false;
    } finally {
      busy.current = false;
      setPending(null);
    }
  }, []);

  return { pending, link, failure, run };
}

export type SignIn = ReturnType<typeof useSignIn>;
