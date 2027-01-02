// Stands in for Herdr's `fs/promises`.
import * as fs from "node:fs/promises";
export const { mkdir, readdir, readFile, rmdir, unlink, writeFile } = fs;
export const exists = (path) => fs.access(path).then(() => true, () => false);
