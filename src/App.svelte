<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, desktop } from './lib/api';
  import { asError, endpoint, filterEntries, scopeLabel, sourceLabel } from './lib/ports';
  import { defaults } from './lib/types';
  import type { Activity, Mode, Plan, PortEntry, Settings, Snapshot } from './lib/types';

  let snapshot = $state<Snapshot | null>(null);
  let settings = $state<Settings>(defaults());
  let selectedKey = $state<string | null>(null);
  let query = $state(''), protocol = $state('all'), mine = $state(false), wildcard = $state(false), ascending = $state(true);
  let listMode = $state<'ports' | 'processes'>('ports');
  const detailTabs = [
    { id: 'process', label: '프로세스' }, { id: 'notes', label: '설명·메모' }, { id: 'ports', label: '사용 포트' },
  ] as const;
  let detailTab = $state<(typeof detailTabs)[number]['id']>('process');
  let paused = $state(false), loading = $state(false), working = $state(false), healthy = $state(false);
  let errorMessage = $state(''), toast = $state(''), clock = $state(Date.now());
  let pending = $state<Plan | null>(null), elevate = $state(false), preferAdmin = $state(false);
  let note = $state(''), savingNote = $state(false), activity = $state<Activity[]>([]);
  let persisting = $state(false);
  let draftRefresh = $state(2000), draftTheme = $state<Settings['theme']>('system');
  let confirmDialog: HTMLDialogElement, preferencesDialog: HTMLDialogElement, activityDialog: HTMLDialogElement, visibilityDialog: HTMLDialogElement;
  let cancelButton = $state<HTMLButtonElement>();
  let searchInput: HTMLInputElement;
  let toastTimer: ReturnType<typeof setTimeout>;
  let initialized = false;
  let refreshTask: Promise<void> | null = null;

  const entries = $derived(snapshot?.entries ?? []);
  const visible = $derived(filterEntries(entries, { query, protocol, mine, wildcard, ascending }));
  const rows = $derived.by(() => {
    if (listMode === 'ports') return visible.map((entry) => [entry]);
    const groups = new Map<number, PortEntry[]>();
    for (const entry of visible) {
      if (entry.pid === null) continue;
      const group = groups.get(entry.pid);
      if (group) group.push(entry); else groups.set(entry.pid, [entry]);
    }
    return [...groups.values()];
  });
  const selected = $derived(rows.flat().find((entry) => entry.key === selectedKey) ?? null);
  const selectedNoteKey = $derived(selected?.noteKey ?? '');
  const savedNote = $derived(selectedNoteKey ? settings.notes[selectedNoteKey] ?? '' : '');
  const processCount = $derived(new Set(entries.flatMap((entry) => entry.pid === null ? [] : [entry.pid])).size);
  const related = $derived(selected?.process ? entries.filter((entry) => entry.process?.identity.pid === selected.process?.identity.pid && entry.process?.identity.startedAt === selected.process?.identity.startedAt) : []);
  const terminationDisabledReason = $derived(
    !desktop ? '실제 프로세스 종료는 데스크톱 앱에서 사용할 수 있습니다.' :
    !selected ? '목록에서 종료할 포트를 선택해 주세요.' :
    selected.termination === 'protected' ? '보호된 시스템 프로세스는 종료할 수 없습니다.' :
    !selected.process || selected.termination === 'unavailable' ? `프로세스 식별 정보를 확인할 수 없습니다. ${snapshot?.platform === 'windows' ? '앱을 관리자 권한으로 다시 실행한 뒤 조회해 주세요.' : '목록을 새로고침하고 조회 권한을 확인해 주세요.'}` :
    !healthy ? '포트 조회에 실패했습니다. 새로고침 후 다시 시도해 주세요.' :
    paused ? '모니터링을 재개한 뒤 종료할 수 있습니다.' :
    working ? '종료 대상을 확인하거나 요청을 처리하고 있습니다.' : ''
  );
  const canTerminate = $derived(!terminationDisabledReason);
  const expired = $derived(pending ? clock >= pending.expiresAt : false);
  const platform = $derived(snapshot?.platform === 'macos' ? 'macOS' : snapshot?.platform === 'windows' ? 'Windows' : '미리보기');
  const primaryMode = $derived<Mode>(snapshot?.platform === 'windows' ? 'force' : 'graceful');

  $effect(() => { document.documentElement.dataset.theme = settings.theme; });
  // Depend on the stable key/value, not the refreshed entry object, so polling
  // does not erase a note while the user is typing.
  $effect(() => { note = selectedNoteKey ? savedNote : ''; });
  $effect(() => {
    const interval = settings.refreshMs;
    const id = setInterval(() => {
      if (document.hidden && snapshot && Date.now() - snapshot.observedAt < 10000) return;
      if (!paused && !pending) void refresh();
    }, interval);
    return () => clearInterval(id);
  });

  function notify(message: string) {
    clearTimeout(toastTimer); toast = message;
    toastTimer = setTimeout(() => { toast = ''; }, 8000);
  }
  function selectEntry(key: string) { selectedKey = key; preferAdmin = false; }
  function navigateDetailTabs(event: KeyboardEvent) {
    const index = detailTabs.findIndex((tab) => tab.id === detailTab);
    const next = event.key === 'ArrowRight' ? (index + 1) % detailTabs.length :
      event.key === 'ArrowLeft' ? (index + detailTabs.length - 1) % detailTabs.length :
      event.key === 'Home' ? 0 : event.key === 'End' ? detailTabs.length - 1 : null;
    if (next === null) return;
    event.preventDefault(); detailTab = detailTabs[next].id;
    document.getElementById(`detail-tab-${detailTab}`)?.focus();
  }
  function selectSummary(view: 'ports' | 'processes' | 'wildcard') {
    query = ''; protocol = 'all'; mine = false; wildcard = view === 'wildcard';
    listMode = view === 'processes' ? 'processes' : 'ports';
    if (!rows.some((group) => group.some((entry) => entry.key === selectedKey))) {
      selectEntry(rows[0]?.[0]?.key ?? '');
    }
  }
  function refresh(): Promise<void> {
    if (refreshTask) return refreshTask;
    if (working || pending) return Promise.resolve();
    loading = true;
    refreshTask = (async () => {
      try {
        const next = await api.snapshot();
        if (!initialized) { selectedKey = next.entries[0]?.key ?? null; initialized = true; }
        else if (!next.entries.some((entry) => entry.key === selectedKey)) selectedKey = null;
        snapshot = next; healthy = true; errorMessage = '';
      } catch (error) { healthy = false; errorMessage = asError(error).message; }
      finally { loading = false; refreshTask = null; }
    })();
    return refreshTask;
  }
  async function persist(next: Settings) {
    if (persisting) throw new Error('설정을 저장 중입니다. 잠시 후 다시 시도해 주세요.');
    persisting = true;
    try { await api.saveSettings(next); settings = next; }
    finally { persisting = false; }
  }
  async function saveNote() {
    if (!selected || savingNote) return;
    const key = selected.noteKey; savingNote = true;
    try {
      const notes = { ...settings.notes };
      if (note.trim()) notes[key] = note.trim(); else delete notes[key];
      await persist({ ...settings, notes });
      notify(desktop ? '메모를 저장했습니다.' : '미리보기 메모를 적용했습니다. 앱을 닫으면 초기화됩니다.');
      await refresh();
    } catch (error) { notify(asError(error).message); }
    finally { savingNote = false; }
  }
  async function openTermination(mode: Mode) {
    if (!selected || !snapshot || !canTerminate) return;
    const key = selected.key;
    working = true;
    try {
      // A poll can replace the backend snapshot while the user clicks. Wait for
      // it, then use its ID and the exact original entry (including start time).
      await refreshTask;
      if (!healthy) { notify('포트 조회에 실패했습니다. 새로고침 후 다시 시도해 주세요.'); return; }
      const current = snapshot.entries.find((entry) => entry.key === key);
      if (!current?.process || ['protected', 'unavailable'].includes(current.termination)) {
        notify('선택한 프로세스 또는 포트 상태가 변경되었습니다. 목록에서 다시 선택해 주세요.'); return;
      }
      pending = await api.prepare(snapshot.id, key, mode);
      elevate = pending.requiresAdmin || preferAdmin;
      clock = Date.now();
      working = false;
      await tick(); confirmDialog.showModal(); cancelButton?.focus();
    } catch (error) { notify(asError(error).message); }
    finally { working = false; }
  }
  function closeConfirmation() { if (!working) { confirmDialog.close(); pending = null; } }
  async function confirmTermination() {
    if (!pending || working || expired) return;
    const plan = pending; working = true;
    try {
      const outcome = await api.terminate(plan.token, elevate);
      preferAdmin = false;
      notify([outcome.message, ...outcome.warnings].join(' '));
    } catch (error) {
      const detail = asError(error);
      preferAdmin = detail.code === 'permission_denied';
      notify(detail.message + (preferAdmin ? ' 다시 종료를 선택하고 관리자 인증 옵션을 사용해 주세요.' : ''));
    } finally {
      working = false; pending = null; confirmDialog.close(); await refresh();
    }
  }
  async function copy(value: string) {
    try { await api.copy(value); notify('복사했습니다.'); } catch (error) { notify(asError(error).message); }
  }
  function openPreferences() {
    draftRefresh = settings.refreshMs; draftTheme = settings.theme; preferencesDialog.showModal();
  }
  async function savePreferences() {
    try { await persist({ ...settings, refreshMs: Number(draftRefresh), theme: draftTheme }); preferencesDialog.close(); notify('설정을 저장했습니다.'); }
    catch (error) { notify(asError(error).message); }
  }
  async function openActivity() {
    try { activity = (await api.activity()).reverse(); activityDialog.showModal(); }
    catch (error) { notify(asError(error).message); }
  }
  function keyboard(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f' && !document.querySelector('dialog[open]')) {
      event.preventDefault(); searchInput.focus(); searchInput.select();
    }
  }
  onMount(() => {
    const id = setInterval(() => { clock = Date.now(); }, 500);
    void (async () => {
      try { settings = await api.settings(); } catch (error) { notify(asError(error).message); }
      await refresh();
    })();
    return () => { clearInterval(id); clearTimeout(toastTimer); };
  });
</script>

<svelte:window onkeydown={keyboard}/>

<main class="shell">
  <header>
    <div><div class="eyebrow">Your local network, at a glance</div><h1>Port Monitor</h1><p class="muted small">사용 중인 포트를 확인하고, 필요한 프로세스를 관리하세요.</p></div>
    <div class="actions">
      <span class:green={healthy && !paused} class="badge"><span class="dot"></span>{!desktop ? '화면 미리보기' : !healthy && snapshot ? '데이터 오래됨' : paused ? '일시 정지' : snapshot ? '모니터링 중' : '연결 중'}</span>
      <button class="btn" onclick={() => { paused = !paused; if (!paused) void refresh(); }} disabled={working || !!pending}>{paused ? '모니터링 재개' : '일시 정지'}</button>
      <button class="btn primary" onclick={() => refresh()} disabled={loading || working || !!pending}>{loading ? '조회 중…' : '↻ 새로고침'}</button>
      <button class="btn icon-button" aria-label="설정" title="설정" onclick={openPreferences} disabled={persisting}>⚙</button>
    </div>
  </header>

  {#if !desktop}
    <div class="notice preview-notice"><strong>브라우저 미리보기</strong><span>예제 데이터입니다. 실제 조회·종료는 데스크톱 앱에서 사용할 수 있습니다.</span><code>npm run app:dev</code></div>
  {/if}
  {#if errorMessage}
    <div class="notice error-notice" role="alert"><strong>포트 정보를 갱신하지 못했습니다.</strong><span>{errorMessage} 이전 데이터의 종료 기능은 잠겨 있습니다.</span><button class="text-button" onclick={() => refresh()} disabled={loading || working}>다시 시도</button></div>
  {/if}

  <div class="stats">
    <button class="stat" class:active={listMode === 'ports' && !wildcard} aria-label="사용 중인 포트 항목 보기" aria-pressed={listMode === 'ports' && !wildcard} aria-controls="port-list" disabled={!snapshot} onclick={() => selectSummary('ports')} title="전체 포트 항목 보기"><span class="stat-label">사용 중인 포트 항목</span><strong>{snapshot ? entries.length : '—'}</strong><span>TCP 수신 대기 + UDP 바인딩</span></button>
    <button class="stat" class:active={listMode === 'processes'} aria-label="소유 프로세스 보기" aria-pressed={listMode === 'processes'} aria-controls="port-list" disabled={!snapshot} onclick={() => selectSummary('processes')} title="같은 PID의 포트를 묶어 프로세스별로 보기"><span class="stat-label">소유 프로세스</span><strong>{snapshot ? processCount : '—'}</strong><span>관측 가능한 고유 PID</span></button>
    <button class="stat" class:active={listMode === 'ports' && wildcard} aria-label="모든 인터페이스 바인딩 보기" aria-pressed={listMode === 'ports' && wildcard} aria-controls="port-list" disabled={!snapshot} onclick={() => selectSummary('wildcard')} title="모든 인터페이스에 바인딩된 포트 보기"><span class="stat-label">모든 인터페이스 바인딩</span><strong>{snapshot ? entries.filter((entry) => entry.scope === 'wildcard').length : '—'}</strong><span>실제 외부 접근 여부는 별도</span></button>
  </div>

  <div class="workspace">
    <section id="port-list" class="list" aria-labelledby="list-title">
      <div class="heading"><h2 id="list-title">{listMode === 'processes' ? '프로세스 목록' : wildcard ? '모든 인터페이스 바인딩 목록' : '포트 목록'} <span class="muted small">{rows.length}개</span></h2><button class="text-button small" onclick={() => { ascending = !ascending; }}>포트 번호 {ascending ? '↑' : '↓'}</button></div>
      <input bind:this={searchInput} bind:value={query} class="search" type="search" placeholder="포트, 프로세스, PID 또는 설명 검색…" aria-label="포트 목록 검색">
      <div class="filterbar" aria-label="목록 필터">
        {#each [['all', '전체'], ['tcp', 'TCP'], ['udp', 'UDP']] as [value, label]}
          <button class="chip" class:active={protocol === value} aria-pressed={protocol === value} onclick={() => { protocol = value; }}>{label}</button>
        {/each}
        <span class="filter-divider"></span><button class="chip" class:active={mine} aria-pressed={mine} onclick={() => { mine = !mine; }}>내 프로세스</button><button class="chip" class:active={wildcard} aria-pressed={wildcard} onclick={() => { wildcard = !wildcard; }}>모든 인터페이스</button>
      </div>
      <div class="table-scroll" class:stale={!healthy && !!snapshot}>
        <table><thead><tr><th scope="col">포트 / 주소</th><th scope="col">프로토콜</th><th scope="col">프로세스 / PID</th><th scope="col">설명</th><th scope="col" class="scope-col">바인딩 범위</th></tr></thead>
          <tbody>
            {#each rows as group (group[0].key)}
              {@const entry = group[0]}
              {@const rowSelected = group.some((item) => item.key === selected?.key)}
              <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions (The native buttons in each row provide keyboard selection.) -->
              <tr class:selected={rowSelected} aria-selected={rowSelected} onclick={() => selectEntry(entry.key)}>
                <td><button class="port-button" aria-label={`${entry.localPort} ${entry.process?.name ?? '상세 정보 없음'} 상세 보기`} aria-pressed={rowSelected} onclick={(event) => { event.stopPropagation(); selectEntry(entry.key); }}>{entry.localPort}</button><span class="secondary mono" title={entry.localAddress}>{entry.localAddress}</span>{#if listMode === 'processes'}<span class="secondary" title={group.map(endpoint).join(', ')}>{group.length}개 포트 항목</span>{/if}</td>
                <td><span class="protocol">{entry.protocol.toUpperCase()}</span><span class="secondary">{entry.family === 'ipv6' ? 'IPv6' : 'IPv4'}</span></td>
                <td><button class="process-button" onclick={(event) => { event.stopPropagation(); selectEntry(entry.key); }}>{entry.process?.name ?? '상세 정보 없음'}</button><span class="secondary mono">{entry.pid ?? '—'} · {entry.process?.isCurrentUser ? '나' : entry.process?.ownerId ?? '확인 불가'}</span></td>
                <td class="description-col" title={settings.notes[entry.noteKey] || entry.descriptions[0]?.text}>{settings.notes[entry.noteKey] || entry.descriptions[0]?.text}<span class="secondary">{settings.notes[entry.noteKey] ? '사용자 메모' : sourceLabel(entry.descriptions[0]?.source ?? 'unknown')}</span></td>
                <td class="scope-col"><span class="badge" class:green={entry.scope === 'loopback'}>{scopeLabel(entry.scope)}</span></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if !snapshot && loading}<div class="empty"><div class="spinner"></div>사용 중인 포트를 조회하고 있습니다…</div>
      {:else if rows.length === 0}<div class="empty"><strong>{listMode === 'processes' ? '표시할 프로세스가 없습니다.' : query || protocol !== 'all' || mine || wildcard ? '조건에 맞는 포트가 없습니다.' : '표시할 포트가 없습니다.'}</strong><p class="small">{snapshot ? '검색 조건과 조회 권한을 확인해 주세요.' : '새로고침을 눌러 다시 조회해 주세요.'}</p></div>{/if}
    </section>

    <aside class="detail" aria-label="선택한 포트 상세">
      {#if selected}
        <div class="detail-header">
        <div class="detail-title"><span class="eyebrow">Port details</span><span class="badge" class:green={selected.termination === 'allowed'}>{selected.termination === 'protected' ? '시스템 보호' : selected.process?.isCurrentUser ? '내 프로세스' : selected.termination === 'requires-admin' ? '관리자 권한 필요' : '정보 제한'}</span></div>
        <div class="detail-port mono">{selected.localPort}<span class="muted port-protocol"> / {selected.protocol.toUpperCase()}</span></div>
        <p class="muted small mono break">{selected.localAddress} · {selected.state === 'listening' ? 'LISTEN' : 'BOUND'}</p>
        <div class="copy-actions"><button class="text-button small" onclick={() => copy(String(selected!.localPort))}>포트 복사</button><button class="text-button small" onclick={() => copy(endpoint(selected!))}>주소 복사</button>{#if selected.pid !== null}<button class="text-button small" onclick={() => copy(String(selected!.pid))}>PID 복사</button>{/if}</div>
        </div>
        <div class="detail-tabs" role="tablist" aria-label="포트 상세 항목">
          {#each detailTabs as tab}
            <button id={`detail-tab-${tab.id}`} role="tab" aria-selected={detailTab === tab.id} aria-controls="detail-panel" tabindex={detailTab === tab.id ? 0 : -1} onclick={() => { detailTab = tab.id; }} onkeydown={navigateDetailTabs}>{tab.label}</button>
          {/each}
        </div>
        <div id="detail-panel" class="detail-content" role="tabpanel" aria-labelledby={`detail-tab-${detailTab}`} tabindex="0">
        {#if detailTab === 'process'}
          <div class="rowline"><span>프로세스명</span><strong>{selected.process?.name ?? '확인 불가'}</strong></div>
          <div class="rowline"><span>PID</span><span class="mono">{selected.pid ?? '—'}</span></div>
          <div class="rowline"><span>소유자</span><span>{selected.process?.isCurrentUser ? '나 · 현재 사용자' : selected.process?.ownerId ?? '권한 제한 또는 이미 종료됨'}</span></div>
          <div class="rowline"><span>바인딩 범위</span><span>{scopeLabel(selected.scope)}</span></div>
          {#if selected.process}<div class="path mono">{selected.process.executablePath}</div>{/if}
        {:else if detailTab === 'notes'}
          <h3 class="section-label">이 포트는 무엇인가요?</h3>
          {#each selected.descriptions.filter((description) => description.source !== 'user') as description}
            <div class="description-item"><p class="detail-copy">{description.text}</p><span class="badge">{sourceLabel(description.source)}</span></div>
          {/each}
          <label class="section-label note-label" for="note">사용자 메모</label><textarea id="note" bind:value={note} maxlength="500" rows="2" placeholder="예: 개인 웹 프로젝트"></textarea>
          <div class="note-footer"><span class="muted">{selected.protocol.toUpperCase()} {selected.localPort} · {selected.process?.name ?? 'unknown'}</span><button class="text-button" onclick={saveNote} disabled={savingNote || persisting || working || note === (settings.notes[selected.noteKey] ?? '')}>{savingNote ? '저장 중…' : '저장'}</button></div>
        {:else}
          <p class="small">이 프로세스가 사용하는 포트 · {related.length}개 항목</p>
          <div class="related-ports">{#each related as entry (entry.key)}<span class="badge mono" title={endpoint(entry)}>{entry.localPort}/{entry.protocol.toUpperCase()} · {entry.family === 'ipv6' ? 'v6' : 'v4'}</span>{/each}{#if !related.length}<span class="muted small">확인 불가</span>{/if}</div>
          {#if snapshot?.platform === 'windows'}<p class="muted small">개발 서버·백그라운드 프로세스의 포트를 해제하려면 강제 종료를 사용하세요. 정상 종료는 창이 있는 앱에 닫기 요청을 보냅니다.</p>{/if}
        {/if}
        </div>
        <div class="detail-actions">
          {#if !terminationDisabledReason}<p class="muted small detail-impact">종료하면 이 프로세스의 다른 포트와 작업도 함께 중단됩니다.</p>{/if}
          {#if terminationDisabledReason}<p id="termination-disabled-reason" class="muted small">{terminationDisabledReason}</p>{/if}
          <button class="btn danger full" aria-describedby={terminationDisabledReason ? 'termination-disabled-reason' : undefined} onclick={() => openTermination(primaryMode)} disabled={!canTerminate}>{!desktop ? '데스크톱 앱에서 종료 가능' : paused ? '모니터링 재개 후 종료 가능' : selected.termination === 'protected' ? '보호된 시스템 프로세스' : selected.termination === 'unavailable' ? '프로세스 확인 불가' : working ? '확인 중…' : primaryMode === 'force' ? '강제 종료…' : '프로세스 종료…'}</button>
          <button class="text-button force-button" aria-describedby={terminationDisabledReason ? 'termination-disabled-reason' : undefined} onclick={() => openTermination(primaryMode === 'force' ? 'graceful' : 'force')} disabled={!canTerminate}>{primaryMode === 'force' ? '정상 종료 요청…' : '강제 종료…'}</button>
        </div>
      {:else}<div class="empty-detail"><div class="eyebrow">Port details</div><h2>포트를 선택하세요</h2><p class="muted small">목록에서 포트 번호를 선택하면 프로세스와 사용 목적을 확인할 수 있습니다.</p></div>{/if}
    </aside>
  </div>

  <footer class="statusline"><span role="status">{paused ? 'Ⅱ 일시 정지' : loading ? '◌ 갱신 중' : healthy ? '● 최신 스냅샷' : '○ 조회 대기'} · {snapshot ? new Date(snapshot.observedAt).toLocaleTimeString('ko-KR') : '아직 조회하지 않음'} · {platform} {snapshot?.elevated ? '관리자' : '일반 사용자'} 보기</span><div class="footer-actions"><span>{settings.refreshMs / 1000}초마다 갱신</span>{#if snapshot?.warnings.length}<button class="text-button" onclick={() => visibilityDialog.showModal()}>조회 범위 안내</button>{/if}<button class="text-button" onclick={openActivity} disabled={working}>최근 활동 ↗</button></div></footer>
</main>

<dialog bind:this={confirmDialog} aria-labelledby="confirm-title" oncancel={(event) => { if (working) event.preventDefault(); else pending = null; }} onclose={() => { if (!working) pending = null; }}>
  {#if pending}
    <div class="eyebrow">Process management</div><h2 id="confirm-title">{pending.mode === 'force' ? '프로세스를 강제 종료할까요?' : '프로세스를 종료할까요?'}</h2>
    <p><strong>{pending.process.name}</strong> <span class="muted mono">PID {pending.process.identity.pid}</span></p>
    <p class="muted">{pending.mode === 'force' ? '즉시 종료하며 저장하지 않은 데이터가 손실될 수 있습니다.' : '정상 종료를 요청하고 최대 5초 동안 결과를 확인합니다.'}</p>
    <div class="impact"><strong>영향을 받는 포트</strong><div class="related-ports">{#each pending.affected as entry}<span class="badge mono">{entry.localPort}/{entry.protocol.toUpperCase()}</span>{/each}</div><p>이 프로세스의 다른 작업도 함께 중단될 수 있습니다.</p></div>
    {#if pending.warning}<p class="muted small">{pending.warning}</p>{/if}
    {#if !snapshot?.elevated}<label class="admin-option"><input type="checkbox" bind:checked={elevate} disabled={working}>관리자 인증으로 실행</label><p class="muted small">{elevate ? `${platform}의 인증창에서 승인합니다. 비밀번호는 앱에 저장되지 않습니다.` : '운영체제에서 허용하는 현재 사용자 권한으로 요청합니다.'}</p>{/if}
    <p class="small" class:danger-text={expired}>{working ? '종료 요청을 처리하고 있습니다…' : expired ? '확인 시간이 만료되었습니다. 취소 후 다시 선택해 주세요.' : `${Math.max(0, Math.ceil((pending.expiresAt - clock) / 1000))}초 이내에 확인해 주세요.`}</p>
    <div class="modal-actions"><button class="btn" bind:this={cancelButton} onclick={closeConfirmation} disabled={working}>취소</button><button class="btn danger" onclick={confirmTermination} disabled={working || expired}>{working ? '처리 중…' : pending.mode === 'force' ? '강제 종료' : '종료 요청'}</button></div>
  {/if}
</dialog>

<dialog bind:this={preferencesDialog} aria-labelledby="settings-title">
  <div class="eyebrow">Preferences</div><h2 id="settings-title">설정</h2>
  <label class="field">갱신 주기<select bind:value={draftRefresh}>{#each [1000, 2000, 5000, 10000] as interval}<option value={interval}>{interval / 1000}초</option>{/each}</select></label>
  <label class="field">화면 테마<select bind:value={draftTheme}><option value="system">시스템 설정</option><option value="light">라이트</option><option value="dark">다크</option></select></label>
  <p class="muted small">설정과 메모는 이 PC에 저장됩니다. 창이 가려지면 갱신 주기를 늘려 자원 사용을 줄입니다.</p>
  <div class="modal-actions"><button class="btn" onclick={() => preferencesDialog.close()}>취소</button><button class="btn primary" onclick={savePreferences} disabled={persisting}>{persisting ? '저장 중…' : '저장'}</button></div>
</dialog>

<dialog class="activity-dialog" bind:this={activityDialog} aria-labelledby="activity-title">
  <div class="eyebrow">Local activity</div><h2 id="activity-title">최근 활동</h2><p class="muted small">종료 요청과 결과를 이 PC에만 저장합니다.</p>
  <div class="activity-list">{#each activity as item}<article><div class="rowline"><strong>{item.processName} <span class="muted mono">{item.pid}</span></strong><time class="muted small">{new Date(item.at).toLocaleString('ko-KR')}</time></div><p class="small">{item.message}</p><span class="badge">{item.mode === 'force' ? '강제 종료' : '정상 종료'}{item.elevated ? ' · 관리자' : ''}</span></article>{:else}<div class="empty">아직 종료 요청 기록이 없습니다.</div>{/each}</div>
  <div class="modal-actions"><button class="btn" onclick={() => activityDialog.close()}>닫기</button></div>
</dialog>

{#if toast}<div class="toast" role="status"><span>{toast}</span><button aria-label="알림 닫기" onclick={() => { toast = ''; }}>×</button></div>{/if}

<dialog bind:this={visibilityDialog} aria-labelledby="visibility-title">
  <div class="eyebrow">Visibility</div><h2 id="visibility-title">조회 범위 안내</h2>
  {#each snapshot?.warnings ?? [] as warning}<p>{warning}</p>{/each}
  <div class="modal-actions"><button class="btn" onclick={() => visibilityDialog.close()}>닫기</button></div>
</dialog>
