// The only way the UI reaches rclone. Calls go through the Rust backend,
// which keeps the RC port and its credentials to itself.
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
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

/** The service a drive is on. "combined" is several others shown as one. */
export type Provider = "gdrive" | "mega" | "koofr" | "backblaze" | "filen" | "pcloud" | "box" | "combined";

export interface Account {
  id: number;
  displayName: string;
  rcloneRemoteName: string;
  provider: Provider;
  /** 0 to 3 take turns; MEGA, Koofr and Backblaze have 4, 5 and 6 to themselves. */
  colorSlot: 0 | 1 | 2 | 3 | 4 | 5 | 6;
  createdAt: string;
  /** The address signed in with, once the service has said. */
  email: string | null;
  /** The drives a combined drive is made of. Empty for any other. */
  members: number[];
}

export interface Entry {
  /** The file id at the service. */
  id: string | null;
  path: string;
  name: string;
  /** -1 when Drive reports no size, as for Google-native files. */
  size: number;
  mimeType: string;
  modTime: string;
  isDir: boolean;
  /** The drives that hold it. Only a folder can be on several. */
  drives: number[];
}

export interface Listing {
  entries: Entry[];
  /** Parts of a combined drive that did not answer, so their files are not shown. */
  missing: { accountId: number; reason: string }[];
}

export interface Item {
  /** Folder holding the item, empty for the root. */
  parent: string;
  name: string;
  isDir: boolean;
  /** The file id, sent when another item in the folder has the same name. */
  id?: string;
  drives: number[];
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

/** For the services without a sign-in page to send people to. */
export interface Login {
  email: string;
  password: string;
  /** Only for accounts with two-step sign-in. */
  code: string;
  /** Only for Backblaze, whose email and password are a key ID and application key. */
  bucket: string;
}

export const connectAccount = (displayName: string, provider: Provider, login: Login | null) =>
  invoke<Account>("connect_account", { displayName, provider, login });

/** Signs an existing account in again. Its pairs stay, and wait for a new review. */
export const reconnectAccount = (accountId: number, login: Login | null) =>
  invoke<void>("reconnect_account", { accountId, login });

export interface PhoneSetup {
  /** Typed on the phone to open what it scanned. */
  code: string;
  /** Each as the outline of its dark squares, `size` squares a side. */
  codes: { size: number; path: string }[];
}

export const phoneSetup = (accountIds: number[]) => invoke<PhoneSetup>("phone_setup", { accountIds });

/** One of the PC's QR codes, as the phone scanned it. */
export interface ScannedPart {
  /** The same for all codes shown together. */
  id: string;
  index: number;
  count: number;
  text: string;
}

export const scanPart = () => invoke<ScannedPart | null>("scan_part");

export const importDrives = (parts: string[], code: string) => invoke<number>("import_drives", { parts, code });

/** Shows several drives as one. No files are moved. */
export const createCombined = (name: string, members: number[]) =>
  invoke<Account>("create_combined", { name, members });

export const updateCombined = (accountId: number, members: number[]) =>
  invoke<void>("update_combined", { accountId, members });

/** Asks the service for the address of an account that does not have it yet. */
export const identifyAccount = (accountId: number) =>
  invoke<Account>("identify_account", { accountId });

export const cancelSignIn = () => invoke<void>("cancel_sign_in");

export const signInLink = () => invoke<string | null>("sign_in_link");

export const renameAccount = (accountId: number, name: string) =>
  invoke<void>("rename_account", { accountId, name });

export const removeAccount = (accountId: number) => invoke<void>("remove_account", { accountId });

export const accountStorage = (accountId: number) =>
  invoke<Storage>("account_storage", { accountId });

export const listFolder = (accountId: number, path = "") =>
  invoke<Listing>("list_folder", { accountId, path });

/** Every file and folder in a drive, for searching it. */
export const listEverything = (accountId: number) => invoke<Listing>("list_everything", { accountId });

export const createFolder = (accountId: number, parent: string, name: string) =>
  invoke<void>("create_folder", { accountId, parent, name });

export const renameItem = (accountId: number, item: Item, newName: string) =>
  invoke<void>("rename_item", { accountId, item, newName });

export const moveItem = (accountId: number, item: Item, newParent: string) =>
  invoke<void>("move_item", { accountId, item, newParent });

export const trashItem = (accountId: number, item: Item) =>
  invoke<void>("trash_item", { accountId, item });

export interface Trash extends Listing {
  /** Drives whose trash can only be seen on the service's own site. */
  elsewhere: number[];
  /** There is more in the trash than Binbo reads. */
  partial: boolean;
}

export const listTrash = (accountId: number) => invoke<Trash>("list_trash", { accountId });

/** Puts an item back where it was. `item` is the id it was listed with. */
export const restoreItem = (accountId: number, item: string) =>
  invoke<void>("restore_item", { accountId, item });

export const openTrashPage = (accountId: number) => invoke<void>("open_trash_page", { accountId });

export const uploadFile = (accountId: number, parent: string, source: string) =>
  invoke<Transfer>("upload_file", { accountId, parent, source });

/** Saves a file as `destination`, replacing what is there. */
export const downloadFile = (accountId: number, item: Item, destination: string) =>
  invoke<Transfer>("download_file", { accountId, item, destination });

/** Puts a copy of a file or folder in a local folder, replacing nothing. */
export const downloadInto = (accountId: number, item: Item, folder: string) =>
  invoke<Transfer>("download_into", { accountId, item, folder });

export const transferProgress = (job: number) => invoke<Progress>("transfer_progress", { job });

export const cancelTransfer = (job: number) => invoke<void>("cancel_transfer", { job });

export const openInBrowser = (fileId: string) => invoke<void>("open_in_browser", { fileId });

/**
 * Where an image, PDF, video or audio file can be read from while it is shown.
 * `file` is its id at Google, for a name shared with another item.
 */
export const previewUrl = (accountId: number, path: string, file: string | null) =>
  `${convertFileSrc("file", "preview")}?${new URLSearchParams({
    account: String(accountId),
    path,
    ...(file && { file }),
  })}`;

export interface TextPreview {
  text: string;
  /** Only the start of a long file is read. */
  truncated: boolean;
}

export const previewText = (accountId: number, path: string, file: string | null) =>
  invoke<TextPreview>("preview_text", { accountId, path, file });

export type Mode = "one_way_up" | "one_way_down" | "two_way";
export type Schedule = "manual" | "hourly" | "daily";
export type Outcome = "running" | "ok" | "failed" | "cancelled" | "interrupted" | "review";

export interface PairSettings {
  accountId: number;
  localPath: string;
  /** Without slashes at either end. */
  remotePath: string;
  mode: Mode;
  skipGdocs: boolean;
  schedule: Schedule;
}

export interface SyncProgress {
  phase: "checking" | "copying" | "removing" | "paused";
  bytes: number;
  totalBytes: number;
  files: number;
  totalFiles: number;
  /** While checking: files and folders looked at, out of about how many. */
  looked: number;
  expected: number;
}

export interface Pair extends PairSettings {
  id: number;
  enabled: boolean;
  reviewedAt: string | null;
  lastRunAt: string | null;
  lastStatus: Outcome | null;
  /** Present while the pair is syncing. */
  progress?: SyncProgress | null;
}

/** A conflict is a file edited on both sides of a two-way pair. Both versions are kept. */
export type Action = "add" | "update" | "trash" | "conflict";

export interface Totals {
  files: number;
  bytes: number;
}

export interface Change {
  path: string;
  action: Action;
  size: number;
  /** The side a two-way change is made to. */
  side: "pc" | "drive" | null;
}

export interface Plan {
  id: number;
  firstReview: boolean;
  /** A two-way pair whose sides have to be compared from scratch. */
  twoWayFirst: boolean;
  add: Totals;
  update: Totals;
  trash: Totals;
  conflict: Totals;
  destinationFiles: number;
  googleSkipped: number;
  sharedNames: number;
  limitPercent: number;
  /** What must be done before the plan may run. */
  confirm: "nothing" | "acknowledge" | "phrase";
  /** A capped list. The totals cover everything. */
  changes: Change[];
}

export interface SyncJob {
  id: number;
  startedAt: string;
  finishedAt: string | null;
  status: Outcome;
  filesAdded: number;
  filesUpdated: number;
  filesTrashed: number;
  bytes: number;
  errorSummary: string | null;
}

export const listPairs = () => invoke<Pair[]>("list_pairs");

export const savePair = (pairId: number | null, settings: PairSettings) =>
  invoke<Pair>("save_pair", { pairId, settings });

export const removePair = (pairId: number) => invoke<void>("remove_pair", { pairId });

/** A dry run. Nothing changes until its plan is started. */
export const planSync = (pairId: number | null, settings: PairSettings) =>
  invoke<Plan>("plan_sync", { pairId, settings });

export const cancelPlan = () => invoke<void>("cancel_plan");

export const startSync = (planId: number, acknowledged: boolean, phrase: string) =>
  invoke<Pair>("start_sync", { planId, acknowledged, phrase });

export const cancelSync = (pairId: number) => invoke<void>("cancel_sync", { pairId });

export const pairHistory = (pairId: number) => invoke<SyncJob[]>("pair_history", { pairId });

/** A pair, a run or the pause switch changed, including from a scheduled check. */
export const onSyncChanged = (handle: () => void): Promise<UnlistenFn> =>
  listen("sync://changed", handle);

export interface CheckProgress {
  looked: number;
  /** About how many there are to look at, or 0 when that is not known. */
  expected: number;
}

/** How far the check for a preview has got. */
export const onCheckProgress = (handle: (progress: CheckProgress) => void): Promise<UnlistenFn> =>
  listen<CheckProgress>("sync://checking", (event) => handle(event.payload));

export type ThemeChoice = "system" | "light" | "dark";

export interface Preferences {
  theme: ThemeChoice;
  startWithWindows: boolean;
  keepInTray: boolean;
  closeToTray: boolean;
  notifyOnReview: boolean;
  maxTransfers: number;
  /** In MB per second, 0 for no limit. */
  uploadLimitMb: number;
  massDeleteLimitPct: number;
  /** The first-run guide has been seen. */
  welcomed: boolean;
  /** Install updates without asking. */
  autoUpdate: boolean;
  /** Sync now starts by itself when nothing is removed. */
  syncWithoutAsking: boolean;
  /** Windows opens Binbo once a day to sync, after which it closes again. */
  dailyRun: boolean;
  /** Minutes after midnight. */
  dailyRunAt: number;
}

export const getPreferences = () => invoke<Preferences>("preferences");

export const savePreferences = (preferences: Preferences) =>
  invoke<void>("save_preferences", { preferences });

export const onPreferences = (handle: (preferences: Preferences) => void): Promise<UnlistenFn> =>
  listen<Preferences>("preferences://changed", (event) => handle(event.payload));

export interface DesktopStatus {
  paused: boolean;
  /** Whether Ctrl Alt B opens Binbo. */
  shortcut: boolean;
}

export const desktopStatus = () => invoke<DesktopStatus>("desktop_status");

export const setPaused = (paused: boolean) => invoke<void>("set_paused", { paused });

export const syncAll = () => invoke<void>("sync_all");

export const showMain = (section: string | null = null) => invoke<void>("show_main", { section });

/** The tray menu asked the main window to open a section. */
export const onNavigate = (handle: (section: string) => void): Promise<UnlistenFn> =>
  listen<string>("navigate", (event) => handle(event.payload));

export const fitTray = (height: number) => invoke<void>("fit_tray", { height });

export const hideTray = () => invoke<void>("hide_tray");

export const quit = () => invoke<void>("quit");

export interface MountedDrive {
  accountId: number;
  letter: string;
  mounted: boolean;
  /** Why it could not be mounted. */
  error: string | null;
}

export interface MountStatus {
  /** WinFsp, the free helper that mounting needs, is installed. */
  available: boolean;
  freeLetters: string[];
  /** The drives the user has asked to have mounted. */
  drives: MountedDrive[];
}

export const mountStatus = () => invoke<MountStatus>("mount_status");

export const mountDrive = (accountId: number, letter: string) =>
  invoke<void>("mount_drive", { accountId, letter });

export const unmountDrive = (accountId: number) => invoke<void>("unmount_drive", { accountId });

export const openDrive = (accountId: number) => invoke<void>("open_drive", { accountId });

export const openMountHelperPage = () => invoke<void>("open_mount_helper_page");

/** Drives were mounted again after the engine started. */
export const onMountsChanged = (handle: () => void): Promise<UnlistenFn> =>
  listen("mounts://changed", handle);

export type SetupPage = "project" | "driveApi" | "consent" | "scopes" | "audience" | "clients" | "koofrPassword" | "backblazeKeys";

/** Opens a page needed to connect a drive in the browser. */
export const openSetupPage = (page: SetupPage) => invoke<void>("open_setup_page", { page });

/** Opens the website of a service, to sign up or tidy up there. */
export const openServicePage = (provider: Provider) => invoke<void>("open_service_page", { provider });

export const openProjectPage = (page: "support") => invoke<void>("open_project_page", { page });

/** The newer version, or null when this one is the newest. */
export const checkForUpdate = () => invoke<string | null>("check_for_update");

/** The version waiting for the user's say, if any. */
export const offeredUpdate = () => invoke<string | null>("offered_update");

/** Downloads the update and restarts Binbo into it. */
export const installUpdate = () => invoke<void>("install_update");

export const onUpdateOffer = (handle: (version: string) => void): Promise<UnlistenFn> =>
  listen<string>("update://offer", (event) => handle(event.payload));

export const openLogFolder = () => invoke<void>("open_log_folder");

export const diagnostics = () => invoke<string>("diagnostics");

// Phone only. Files move through a private folder, as rclone cannot reach the rest.

/** Copies of the files the user chose, ready to upload. */
export const pickFiles = () => invoke<string[]>("pick_files");

/** An empty folder to download one file into. */
export const downloadFolder = (purpose: "open" | "save") => invoke<string>("download_folder", { purpose });

/** Moves a downloaded file into the phone's Downloads. */
export const saveFile = (path: string) => invoke<void>("save_file", { path });

export const openFile = (path: string) => invoke<void>("open_file", { path });

export const discardFile = (path: string) => invoke<void>("discard_file", { path });

export const keepWorking = (on: boolean) => invoke<void>("keep_working", { on });
