// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { tick } from 'svelte';
import { defaults } from './lib/types';
import type { Mode, Plan } from './lib/types';
import { previewSnapshot } from './lib/preview';

const mocks = vi.hoisted(() => ({
  snapshot: vi.fn(), settings: vi.fn(), saveSettings: vi.fn(), activity: vi.fn(),
  prepare: vi.fn(), terminate: vi.fn(), copy: vi.fn(),
}));
vi.mock('./lib/api', () => ({ desktop: true, api: mocks }));
import App from './App.svelte';

beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});
beforeEach(() => {
  vi.resetAllMocks();
  mocks.settings.mockResolvedValue({ ...defaults(), refreshMs: 1000 });
  mocks.snapshot.mockImplementation(async () => ({ ...previewSnapshot(), id: crypto.randomUUID(), platform: 'macos' }));
  mocks.saveSettings.mockResolvedValue(undefined);
  mocks.activity.mockResolvedValue([]);
  mocks.prepare.mockImplementation(async (_id: string, _key: string, mode: Mode): Promise<Plan> => {
    const snapshot = previewSnapshot();
    return { token: 'one-use', expiresAt: Date.now() + 30000, process: snapshot.entries[0].process!,
      affected: snapshot.entries.filter((e) => e.pid === 18420), mode, requiresAdmin: false, warning: null };
  });
  mocks.terminate.mockResolvedValue({ status: 'still-running', message: '아직 실행 중입니다.', warnings: [] });
});
afterEach(cleanup);

async function start() {
  render(App);
  await screen.findByRole('button', { name: '3000 node 상세 보기' });
}

describe('desktop UI behavior', () => {
  it('keeps an unsaved note through a fresh polling snapshot', async () => {
    await start();
    const note = screen.getByLabelText('사용자 메모') as HTMLTextAreaElement;
    await fireEvent.input(note, { target: { value: '작성 중인 프로젝트 메모' } });
    await waitFor(() => expect(mocks.snapshot.mock.calls.length).toBeGreaterThanOrEqual(2), { timeout: 2500 });
    await tick();
    expect(note.value).toBe('작성 중인 프로젝트 메모');
  });
  it('requires confirmation and never automatically escalates to a force kill', async () => {
    await start();
    await fireEvent.click(screen.getByRole('button', { name: '프로세스 종료…' }));
    const dialog = await screen.findByRole('dialog', { name: '프로세스를 종료할까요?' });
    expect(dialog.textContent).toContain('24678/TCP');
    expect(document.activeElement?.textContent).toBe('취소');
    expect(mocks.terminate).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: '종료 요청' }));
    await waitFor(() => expect(mocks.terminate).toHaveBeenCalledWith('one-use', false));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: '프로세스를 종료할까요?' })).toBeNull());
    expect(mocks.terminate).toHaveBeenCalledTimes(1);
    expect(mocks.prepare.mock.calls[0][2]).toBe('graceful');
  });
  it('uses a new explicit force plan and forwards the admin selection', async () => {
    await start();
    await fireEvent.click(screen.getByRole('button', { name: '강제 종료…' }));
    await screen.findByRole('dialog', { name: '프로세스를 강제 종료할까요?' });
    expect(mocks.prepare.mock.calls[0][2]).toBe('force');
    await fireEvent.click(screen.getByLabelText('관리자 인증으로 실행'));
    await fireEvent.click(screen.getByRole('button', { name: '강제 종료' }));
    await waitFor(() => expect(mocks.terminate).toHaveBeenCalledWith('one-use', true));
  });
  it('disables termination after a failed refresh while retaining the last list', async () => {
    await start();
    mocks.snapshot.mockRejectedValueOnce({ code: 'timeout', message: '수집 시간 초과' });
    await fireEvent.click(screen.getByRole('button', { name: '↻ 새로고침' }));
    expect((await screen.findByRole('alert')).textContent).toContain('수집 시간 초과');
    expect(screen.getByRole('button', { name: '3000 node 상세 보기' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '프로세스 종료…' })).toHaveProperty('disabled', true);
  });
  it('does not replace a vanished selection with a different process', async () => {
    await start();
    const changed = previewSnapshot(); changed.entries = changed.entries.filter((e) => e.localPort !== 3000);
    mocks.snapshot.mockResolvedValueOnce(changed);
    await fireEvent.click(screen.getByRole('button', { name: '↻ 새로고침' }));
    await screen.findByRole('heading', { name: '포트를 선택하세요' });
    expect(screen.queryByRole('button', { name: '프로세스 종료…' })).toBeNull();
  });
});
