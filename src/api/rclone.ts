// The only way the UI reaches rclone. Calls go through the Rust backend,
// which keeps the RC port and its credentials to itself.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type EngineStatus =
  | { state: "starting" }
  | { state: "ready"; version: string; recoveredFrom: string | null }
  | { state: "restarting"; reason: string }
  | { state: "failed"; reason: string }
  | { state: "stopped" };

export interface GoogleClient {
  clientId: string | null;
  hasSecret: boolean;
}

export interface Account {
  id: number;
  displayName: string;
  rcloneRemoteName: string;
  provider: string;
  colorSlot: 0 | 1 | 2 | 3;
  createdAt: string;
}

export interface Entry {
  path: string;
  name: string;
  /** -1 when Drive reports no size, as for Google-native files. */
  size: number;
  mimeType: string;
  modTime: string;
  isDir: boolean;
}

export const engineStatus = () => invoke<EngineStatus>("engine_status");

export const onEngineStatus = (handle: (status: EngineStatus) => void): Promise<UnlistenFn> =>
  listen<EngineStatus>("engine://status", (event) => handle(event.payload));

export const restartEngine = () => invoke<void>("restart_engine");

export const googleClient = () => invoke<GoogleClient>("google_client");

export const saveGoogleClient = (clientId: string, clientSecret: string | null) =>
  invoke<void>("save_google_client", { clientId, clientSecret });

export const listAccounts = () => invoke<Account[]>("list_accounts");

export const connectAccount = (displayName: string) =>
  invoke<Account>("connect_account", { displayName });

export const cancelSignIn = () => invoke<void>("cancel_sign_in");

export const signInLink = () => invoke<string | null>("sign_in_link");

export const listFolder = (accountId: number, path = "") =>
  invoke<Entry[]>("list_folder", { accountId, path });
