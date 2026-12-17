import { resolve } from 'node:path';
import { run } from './toolchain.mjs';
run(process.execPath, [resolve('node_modules/@tauri-apps/cli/tauri.js'), ...process.argv.slice(2)]);
