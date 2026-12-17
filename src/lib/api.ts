import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Activity, Mode, Outcome, Plan, Settings, Snapshot } from './types';
import { defaults } from './types';
import { previewSnapshot } from './preview';

export const desktop = isTauri();
export const api = {
  snapshot: (): Promise<Snapshot> => desktop ? invoke('refresh_snapshot') : Promise.resolve(previewSnapshot()),
  settings: (): Promise<Settings> => desktop ? invoke('load_settings') : Promise.resolve(defaults()),
  saveSettings: (settings: Settings): Promise<void> => desktop ? invoke('save_settings', { settings }) : Promise.resolve(),
  activity: (): Promise<Activity[]> => desktop ? invoke('get_activity') : Promise.resolve([]),
  prepare: (snapshotId: string, entryKey: string, mode: Mode): Promise<Plan> => invoke('prepare_termination', { snapshotId, entryKey, mode }),
  terminate: (token: string, elevate: boolean): Promise<Outcome> => invoke('terminate_process', { token, elevate }),
  copy: (text: string): Promise<void> => desktop ? invoke('copy_text', { text }) : navigator.clipboard.writeText(text),
};
