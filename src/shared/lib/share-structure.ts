/**
 * Returns `next`, but with every part that equals the same part of `prev` replaced by `prev`'s
 * object. A poll that brings back the same data then keeps the same account objects, so memoized
 * cards see unchanged props and skip rendering; only what actually changed gets new objects.
 *
 * Arrays of objects with a string `id` are matched by id, so reordering keeps each item's object.
 * Only plain objects and arrays are compared; anything else is taken from `next`.
 */
export function shareStructure<T>(prev: unknown, next: T): T {
  if (Object.is(prev, next)) return prev as T;
  if (Array.isArray(prev) && Array.isArray(next)) return shareArray(prev, next) as T;
  if (isPlainObject(prev) && isPlainObject(next)) return shareObject(prev, next) as T;
  return next;
}

function shareArray(prev: unknown[], next: unknown[]): unknown[] {
  const byId = idIndex(prev);
  let same = prev.length === next.length;
  const out = next.map((item, index) => {
    const id = itemId(item);
    const previous = byId && id !== undefined ? byId.get(id) : prev[index];
    const shared = shareStructure(previous, item);
    if (shared !== prev[index]) same = false;
    return shared;
  });
  return same ? prev : out;
}

function shareObject(prev: Record<string, unknown>, next: Record<string, unknown>): Record<string, unknown> {
  const keys = Object.keys(next);
  let same = keys.length === Object.keys(prev).length;
  const out: Record<string, unknown> = {};
  for (const key of keys) {
    const shared = shareStructure(prev[key], next[key]);
    out[key] = shared;
    if (shared !== prev[key] || !Object.hasOwn(prev, key)) same = false;
  }
  return same ? prev : out;
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (value === null || typeof value !== "object") return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

function itemId(item: unknown): string | undefined {
  return isPlainObject(item) && typeof item.id === "string" ? item.id : undefined;
}

/** Items by id when every item has a distinct string id; otherwise null (match by position). */
function idIndex(items: unknown[]): Map<string, unknown> | null {
  if (items.length === 0) return null;
  const byId = new Map<string, unknown>();
  for (const item of items) {
    const id = itemId(item);
    if (id === undefined || byId.has(id)) return null;
    byId.set(id, item);
  }
  return byId;
}
