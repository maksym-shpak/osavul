import fs = require("fs");

function size(path: string): number {
  return fs.statSync(path).size;
}

export = { size };
