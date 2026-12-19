import { readFileSync } from "node:fs";

export interface Opts { strict: boolean }

export function load(path: string, opts: Opts): string | null {
  const text = readFileSync(path, "utf8");
  return opts.strict && text === "" ? null : text;
}

const data = await Promise.resolve(1);
export const meta = import.meta.url;
export { data };
