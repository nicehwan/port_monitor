// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { defaults } from './lib/types';
import type { Mode, Plan, Snapshot } from './lib/types';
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
  it('selects the port from a row cell and prepares termination for that exact entry', async () => {
    await start();
    const button = screen.getByRole('button', { name: '5432 postgres 상세 보기' });
    const row = button.closest('tr')!;
    await fireEvent.click(row.cells[3]);
    expect(row.getAttribute('aria-selected')).toBe('true');
    const detail = screen.getByRole('complementary', { name: '선택한 포트 상세' });
    expect(within(detail).getByText('/example/bin/postgres')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: '프로세스 종료…' }));
    await screen.findByRole('dialog', { name: '프로세스를 종료할까요?' });
    expect(mocks.prepare.mock.calls[0][1]).toBe('preview:5432');
    expect(mocks.terminate).not.toHaveBeenCalled();
  });
  it('switches summary cards to wildcard ports and all ports, clearing conflicting filters', async () => {
    await start();
    await fireEvent.input(screen.getByRole('searchbox', { name: '포트 목록 검색' }), { target: { value: 'postgres' } });
    await fireEvent.click(screen.getByRole('button', { name: 'UDP' }));
    const wildcard = screen.getByRole('button', { name: '모든 인터페이스 바인딩 보기' });
    await fireEvent.click(wildcard.querySelector('strong')!);
    expect(wildcard.getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('heading', { name: '모든 인터페이스 바인딩 목록 1개' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: '3000 node 상세 보기' })).toBeNull();
    expect(screen.getByRole('button', { name: '8080 python3 상세 보기' })).toHaveProperty('ariaPressed', 'true');
    expect(screen.getByRole('searchbox', { name: '포트 목록 검색' })).toHaveProperty('value', '');
    const all = screen.getByRole('button', { name: '사용 중인 포트 항목 보기' });
    await fireEvent.click(all.querySelector('strong')!);
    expect(all.getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('heading', { name: '포트 목록 5개' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '3000 node 상세 보기' })).toBeTruthy();
  });
  it('shows one row per owning PID and keeps all of the selected process ports in the details', async () => {
    await start();
    await fireEvent.click(screen.getByRole('button', { name: '24678 node 상세 보기' }));
    const processes = screen.getByRole('button', { name: '소유 프로세스 보기' });
    await fireEvent.click(processes.querySelector('strong')!);
    expect(processes.getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('heading', { name: '프로세스 목록 4개' })).toBeTruthy();
    expect(screen.getAllByRole('row')).toHaveLength(5);
    const node = screen.getByRole('button', { name: '3000 node 상세 보기' });
    expect(node.closest('tr')?.getAttribute('aria-selected')).toBe('true');
    expect(within(node.closest('tr')!).getByText('2개 포트 항목')).toBeTruthy();
    await fireEvent.click(screen.getByRole('tab', { name: '사용 포트' }));
    const detail = screen.getByRole('complementary', { name: '선택한 포트 상세' });
    expect(within(detail).getByText('3000/TCP · v4')).toBeTruthy();
    expect(within(detail).getByText('24678/TCP · v4')).toBeTruthy();
  });
  it('keeps an unsaved note through a fresh polling snapshot', async () => {
    await start();
    await fireEvent.click(screen.getByRole('tab', { name: '설명·메모' }));
    const note = screen.getByLabelText('사용자 메모') as HTMLTextAreaElement;
    await fireEvent.input(note, { target: { value: '작성 중인 프로젝트 메모' } });
    await waitFor(() => expect(mocks.snapshot.mock.calls.length).toBeGreaterThanOrEqual(2), { timeout: 2500 });
    await tick();
    expect(note.value).toBe('작성 중인 프로젝트 메모');
  });
  it('preserves an unsaved note across detail tabs and keeps termination available', async () => {
    await start();
    await fireEvent.click(screen.getByRole('tab', { name: '설명·메모' }));
    await fireEvent.input(screen.getByLabelText('사용자 메모'), { target: { value: '탭을 바꿔도 유지할 메모' } });
    await fireEvent.click(screen.getByRole('tab', { name: '사용 포트' }));
    expect(screen.getByRole('tabpanel', { name: '사용 포트' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '프로세스 종료…' })).toHaveProperty('disabled', false);
    await fireEvent.click(screen.getByRole('tab', { name: '설명·메모' }));
    expect(screen.getByLabelText('사용자 메모')).toHaveProperty('value', '탭을 바꿔도 유지할 메모');
  });
  it('supports keyboard navigation between detail tabs', async () => {
    await start();
    const process = screen.getByRole('tab', { name: '프로세스' });
    process.focus();
    await fireEvent.keyDown(process, { key: 'ArrowRight' });
    expect(screen.getByRole('tabpanel', { name: '설명·메모' })).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole('tab', { name: '설명·메모' }));
    await fireEvent.keyDown(document.activeElement!, { key: 'End' });
    expect(screen.getByRole('tabpanel', { name: '사용 포트' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '강제 종료…' })).toBeTruthy();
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
  it('offers force termination as the Windows primary action and waits for confirmation', async () => {
    mocks.snapshot.mockImplementation(async () => ({ ...previewSnapshot(), id: crypto.randomUUID(), platform: 'windows' }));
    await start();
    const primary = screen.getByRole('button', { name: '강제 종료…' });
    expect(primary.classList.contains('full')).toBe(true);
    await fireEvent.click(primary);
    const dialog = await screen.findByRole('dialog', { name: '프로세스를 강제 종료할까요?' });
    expect(dialog.textContent).toContain('저장하지 않은 데이터가 손실될 수 있습니다');
    expect(dialog.textContent).toContain('24678/TCP');
    expect(mocks.prepare.mock.calls[0][2]).toBe('force');
    expect(mocks.terminate).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: '취소' }));
    expect(mocks.terminate).not.toHaveBeenCalled();
    await fireEvent.click(primary);
    await screen.findByRole('dialog', { name: '프로세스를 강제 종료할까요?' });
    await fireEvent.click(screen.getByRole('button', { name: '강제 종료' }));
    await waitFor(() => expect(mocks.terminate).toHaveBeenCalledWith('one-use', false));
    expect(mocks.prepare.mock.calls.map((call) => call[2])).toEqual(['force', 'force']);
  });
  it('keeps Windows graceful termination explicit without automatically forcing an unsupported process', async () => {
    mocks.snapshot.mockImplementation(async () => ({ ...previewSnapshot(), id: crypto.randomUUID(), platform: 'windows' }));
    mocks.terminate.mockResolvedValue({ status: 'unsupported', message: '정상 종료를 지원하지 않습니다. 강제 종료를 선택해 주세요.', warnings: [] });
    await start();
    await fireEvent.click(screen.getByRole('button', { name: '정상 종료 요청…' }));
    await screen.findByRole('dialog', { name: '프로세스를 종료할까요?' });
    expect(mocks.prepare.mock.calls[0][2]).toBe('graceful');
    await fireEvent.click(screen.getByRole('button', { name: '종료 요청' }));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: '프로세스를 종료할까요?' })).toBeNull());
    expect(mocks.terminate).toHaveBeenCalledTimes(1);
    expect(mocks.prepare).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: '강제 종료…' })).toHaveProperty('disabled', false);
  });
  it('disables termination after a failed refresh while retaining the last list', async () => {
    await start();
    mocks.snapshot.mockRejectedValueOnce({ code: 'timeout', message: '수집 시간 초과' });
    await fireEvent.click(screen.getByRole('button', { name: '↻ 새로고침' }));
    expect((await screen.findByRole('alert')).textContent).toContain('수집 시간 초과');
    expect(screen.getByRole('button', { name: '3000 node 상세 보기' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '프로세스 종료…' })).toHaveProperty('disabled', true);
  });
  it('accepts Windows force selection during a slow refresh and prepares against the refreshed snapshot', async () => {
    const initial = { ...previewSnapshot(), id: 'initial', platform: 'windows' };
    mocks.snapshot.mockResolvedValue(initial);
    await start();
    let finish!: (snapshot: Snapshot) => void;
    mocks.snapshot.mockImplementationOnce(() => new Promise<Snapshot>((resolve) => { finish = resolve; }));
    await fireEvent.click(screen.getByRole('button', { name: '↻ 새로고침' }));
    const force = screen.getByRole('button', { name: '강제 종료…' });
    expect(force).toHaveProperty('disabled', false);
    await fireEvent.click(force);
    expect(mocks.prepare).not.toHaveBeenCalled();
    finish({ ...initial, id: 'refreshed' });
    await screen.findByRole('dialog', { name: '프로세스를 강제 종료할까요?' });
    expect(mocks.prepare).toHaveBeenCalledWith('refreshed', initial.entries[0].key, 'force');
    expect(mocks.terminate).not.toHaveBeenCalled();
  });
  it('does not prepare a replacement process when the selected process vanishes during refresh', async () => {
    const initial = { ...previewSnapshot(), platform: 'windows' };
    mocks.snapshot.mockResolvedValue(initial);
    await start();
    let finish!: (snapshot: Snapshot) => void;
    mocks.snapshot.mockImplementationOnce(() => new Promise<Snapshot>((resolve) => { finish = resolve; }));
    await fireEvent.click(screen.getByRole('button', { name: '↻ 새로고침' }));
    await fireEvent.click(screen.getByRole('button', { name: '강제 종료…' }));
    const replacement = previewSnapshot();
    replacement.entries[0] = { ...replacement.entries[0], key: 'replacement', pid: 99999 };
    finish({ ...replacement, platform: 'windows' });
    await screen.findByText('선택한 프로세스 또는 포트 상태가 변경되었습니다. 목록에서 다시 선택해 주세요.');
    expect(mocks.prepare).not.toHaveBeenCalled();
    expect(mocks.terminate).not.toHaveBeenCalled();
  });
  it('does not prepare termination if the in-flight refresh fails', async () => {
    mocks.snapshot.mockResolvedValue({ ...previewSnapshot(), platform: 'windows' });
    await start();
    let fail!: (error: unknown) => void;
    mocks.snapshot.mockImplementationOnce(() => new Promise<Snapshot>((_resolve, reject) => { fail = reject; }));
    await fireEvent.click(screen.getByRole('button', { name: '↻ 새로고침' }));
    await fireEvent.click(screen.getByRole('button', { name: '강제 종료…' }));
    fail({ code: 'timeout', message: '수집 시간 초과' });
    await screen.findByText('포트 조회에 실패했습니다. 새로고침 후 다시 시도해 주세요.');
    expect(mocks.prepare).not.toHaveBeenCalled();
    expect(await screen.findByRole('button', { name: '강제 종료…' })).toHaveProperty('disabled', true);
  });
  it('allows another user process on Windows and preselects administrator authentication', async () => {
    const snapshot = { ...previewSnapshot(), platform: 'windows' };
    snapshot.entries[0].termination = 'requires-admin';
    snapshot.entries[0].process!.isCurrentUser = false;
    mocks.snapshot.mockResolvedValue(snapshot);
    mocks.prepare.mockImplementation(async (_id: string, _key: string, mode: Mode): Promise<Plan> => ({
      token: 'admin-plan', expiresAt: Date.now() + 30000, process: snapshot.entries[0].process!,
      affected: snapshot.entries.filter((e) => e.pid === 18420), mode, requiresAdmin: true, warning: null,
    }));
    await start();
    const button = screen.getByRole('button', { name: '강제 종료…' });
    expect(button).toHaveProperty('disabled', false);
    await fireEvent.click(button);
    await screen.findByRole('dialog', { name: '프로세스를 강제 종료할까요?' });
    expect(screen.getByLabelText('관리자 인증으로 실행')).toHaveProperty('checked', true);
    await fireEvent.click(screen.getByRole('button', { name: '강제 종료' }));
    await waitFor(() => expect(mocks.terminate).toHaveBeenCalledWith('admin-plan', true));
  });
  it.each(['protected', 'unavailable'] as const)('explains why Windows termination is disabled for %s', async (termination) => {
    const snapshot = { ...previewSnapshot(), platform: 'windows' };
    snapshot.entries[0].termination = termination;
    if (termination === 'unavailable') snapshot.entries[0].process = null;
    mocks.snapshot.mockResolvedValue(snapshot);
    render(App);
    const button = await screen.findByRole('button', { name: termination === 'protected' ? '보호된 시스템 프로세스' : '프로세스 확인 불가' });
    expect(button).toHaveProperty('disabled', true);
    const reason = document.getElementById(button.getAttribute('aria-describedby')!);
    expect(reason?.textContent).toContain(termination === 'protected' ? '보호된 시스템 프로세스' : '프로세스 식별 정보를 확인할 수 없습니다');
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
