export function listLength(list?: readonly number[]): number | null {
  if (list === undefined) return null;
  return list.length;
}
