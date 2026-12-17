import { existsSync } from 'node:fs';
import { resolve, delimiter } from 'node:path';
import { spawn } from 'node:child_process';

export function run(command, args, extraEnv = {}) {
  const env = { ...process.env, ...extraEnv };
  const localCargo = resolve('.tools/cargo');
  const localRustup = resolve('.tools/rustup');
  if (existsSync(localCargo) && existsSync(localRustup)) {
    env.CARGO_HOME = localCargo;
    env.RUSTUP_HOME = localRustup;
    env.PATH = `${resolve(localCargo, 'bin')}${delimiter}${env.PATH || ''}`;
  }
  return new Promise((done) => {
    const child = spawn(command, args, { stdio: 'inherit', env, shell: false });
    child.on('error', (error) => { console.error(error.message); process.exitCode = 1; done(1); });
    child.on('exit', (code) => { process.exitCode = code ?? 1; done(code ?? 1); });
  });
}
