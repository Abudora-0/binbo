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
  /** The Drive file id. */
  id: string | null;
  path: string;
  name: string;
  /** -1 when Drive reports no size, as for Google-native files. */
  size: number;
  mimeType: string;
  modTime: string;
  isDir: boolean;
}

export interface Item {
  /** Folder holding the item, empty for the root. */
  parent: string;
  name: string;
  isDir: boolean;
}

/** Values are null for accounts without a storage limit. */
export interface Storage {
  total: number | null;
  used: number | null;
  free: number | null;
}

export interface Transfer {
  job: number;
  /** The name at the destination, numbered if the original was taken. */
  name: string;
}

export interface Progress {
  finished: boolean;
  success: boolean;
  error: string;
  bytes: number;
  totalBytes: number;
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

export const renameAccount = (accountId: number, name: string) =>
  invoke<void>("rename_account", { accountId, name });

export const removeAccount = (accountId: number) => invoke<void>("remove_account", { accountId });

export const accountStorage = (accountId: number) =>
  invoke<Storage>("account_storage", { accountId });

export const listFolder = (accountId: number, path = "") =>
  invoke<Entry[]>("list_folder", { accountId, path });

export const createFolder = (accountId: number, parent: string, name: string) =>
  invoke<void>("create_folder", { accountId, parent, name });

export const renameItem = (accountId: number, item: Item, newName: string) =>
  invoke<void>("rename_item", { accountId, item, newName });

export const moveItem = (accountId: number, item: Item, newParent: string) =>
  invoke<void>("move_item", { accountId, item, newParent });

export const trashItem = (accountId: number, item: Item) =>
  invoke<void>("trash_item", { accountId, item });

export const uploadFile = (accountId: number, parent: string, source: string) =>
  invoke<Transfer>("upload_file", { accountId, parent, source });

/** `destination` is the file to write, or for a folder, the local folder to copy into. */
export const downloadItem = (accountId: number, item: Item, destination: string) =>
  invoke<Transfer>("download_item", { accountId, item, destination });

export const transferProgress = (job: number) => invoke<Progress>("transfer_progress", { job });

export const cancelTransfer = (job: number) => invoke<void>("cancel_transfer", { job });

export const openInBrowser = (fileId: string) => invoke<void>("open_in_browser", { fileId });
