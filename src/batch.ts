export interface Batch<T> {
  /** Those it failed for, and any it never reached. */
  left: T[];
  /** What went wrong first. */
  failure: { item: T; reason: string } | null;
}

/** Works through the items, `atOnce` at a time, carrying on past any that fail. */
export async function runBatch<T>(
  items: T[],
  atOnce: number,
  work: (item: T) => Promise<unknown>,
  onDone: (count: number) => void,
  stopped: () => boolean,
): Promise<Batch<T>> {
  const waiting = [...items];
  const failed: T[] = [];
  let failure: Batch<T>["failure"] = null;
  let done = 0;

  async function next() {
    while (waiting.length > 0 && !stopped()) {
      const item = waiting.shift()!;
      try {
        await work(item);
      } catch (reason) {
        failed.push(item);
        failure ??= { item, reason: String(reason) };
      }
      onDone(++done);
    }
  }
  await Promise.all(Array.from({ length: atOnce }, next));
  return { left: [...failed, ...waiting], failure };
}
