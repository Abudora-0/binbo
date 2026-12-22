// What Binbo knows about each service, and how combined drives relate to the others.
import type { Account, Provider } from "./api/rclone";

export type ServiceName = Exclude<Provider, "combined">;

interface Service {
  name: string;
  /** Storage on the free plan. */
  freePlan: string;
  /** Said to be the one asking for access, for services rclone signs in to by itself. */
  viaRclone?: boolean;
  /** Worth knowing before choosing it. */
  limit?: string;
  /** How long its trash keeps files, where that is the same for everyone. */
  trashDays?: number;
}

export const SERVICES: Record<ServiceName, Service> = {
  gdrive: { name: "Google Drive", freePlan: "15 GB", trashDays: 30 },
  mega: { name: "MEGA", freePlan: "20 GB", limit: "One-way sync only" },
  pcloud: { name: "pCloud", freePlan: "10 GB", viaRclone: true },
  box: { name: "Box", freePlan: "10 GB", viaRclone: true, limit: "Files up to 250 MB" },
};

export const SERVICE_NAMES = Object.keys(SERVICES) as ServiceName[];

export const isCombined = (account: Account) => account.provider === "combined";

export const serviceName = (account: Account) =>
  account.provider === "combined" ? "Combined" : SERVICES[account.provider].name;

/** The accounts that hold a drive's files: itself, or the ones it combines. */
export const holdersOf = (account: Account, accounts: Account[]) =>
  isCombined(account) ? accounts.filter((other) => account.members.includes(other.id)) : [account];

/** The combined drive an account is part of. */
export const combinedWith = (account: Account, accounts: Account[]) =>
  accounts.find((other) => other.members.includes(account.id));

/** Drives as the user thinks of them: a combined one stands in for its parts. */
export const topLevel = (accounts: Account[]) => accounts.filter((account) => !combinedWith(account, accounts));

/** Whether two accounts reach any of the same files. */
export const shareFiles = (a: Account, b: Account) =>
  a.id === b.id || a.members.includes(b.id) || b.members.includes(a.id);

export const hasService = (account: Account, accounts: Account[], service: ServiceName) =>
  holdersOf(account, accounts).some((holder) => holder.provider === service);

/** MEGA keeps no times, and a combined drive may be missing a part for a moment. */
export const canSyncTwoWay = (account: Account) => account.provider !== "mega" && !isCombined(account);
