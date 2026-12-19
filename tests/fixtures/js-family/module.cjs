#!/usr/bin/env node
const path = require("path");

function resolve(p) {
  return p || path.resolve(".");
}

module.exports = { resolve };
if (require.main === module) {
  console.log(resolve(process.argv[2]));
}
