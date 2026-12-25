// What Binbo knows about each service, and how combined drives relate to the others.
import type { Account, Provider } from "./api/rclone";

export type ServiceName = Exclude<Provider, "combined">;

interface Service {
  name: string;
  /** Storage on the free plan. */
  freePlan: string;
  /** What is typed in Binbo, for services without a sign-in page for apps. */
  typed?: "password" | "app password" | "application key";
  /** Worth knowing before choosing it. */
  limit?: string;
  /** How long its trash keeps files, where that is the same for everyone. */
  trashDays?: number;
}

export const SERVICES: Record<ServiceName, Service> = {
  gdrive: { name: "Google Drive", freePlan: "15 GB", trashDays: 30 },
  mega: { name: "MEGA", freePlan: "20 GB", typed: "password", limit: "One-way sync only" },
  koofr: { name: "Koofr", freePlan: "10 GB", typed: "app password" },
  backblaze: { name: "Backblaze B2", freePlan: "10 GB", typed: "application key", limit: "Cannot be combined" },
  filen: { name: "Filen", freePlan: "10 GB" },
  pcloud: { name: "pCloud", freePlan: "10 GB" },
  box: { name: "Box", freePlan: "10 GB" },
};

/** The services a drive can be added from. pCloud and Box were offered in 1.4.0 only, Filen in 1.5.0. */
export const SERVICE_NAMES: ServiceName[] = ["gdrive", "mega", "koofr", "backblaze"];

/** The color a service is shown in before a drive of it exists. */
export const serviceSlot = (service: ServiceName): Account["colorSlot"] =>
  service === "mega" ? 4 : service === "koofr" ? 5 : service === "backblaze" ? 6 : 0;

export const canSignIn = ({ provider }: Account) =>
  provider !== "combined" && SERVICE_NAMES.includes(provider);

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
