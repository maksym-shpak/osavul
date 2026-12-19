import { join } from "node:path";

export function base(dir, name) {
  return name ? join(dir, name) : dir;
}

export const twice = (n) => n * 2;
export default function main(args) {
  for (const a of args) {
    if (a === "-v") {
      return true;
    }
  }
  return false;
}
