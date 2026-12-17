'use strict';
const $ = id => document.getElementById(id);
const icons = {
  plus:'<path d="M12 5v14M5 12h14"/>', search:'<circle cx="10" cy="10" r="6"/><path d="m15 15 5 5"/>',
  monitor:'<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  bell:'<path d="M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M10 21h4"/>',
  folder:'<path d="M3 8V5h6l3 3h9v12H3Z"/>', logout:'<path d="M9 4H4v16h5m6-13 5 5-5 5m-5-5h10"/>',
  close:'<path d="m6 6 12 12M6 18 18 6"/>', menu:'<path d="M4 6h16M4 12h16M4 18h16"/>',
  expand:'<path d="M8 3H3v5m13-5h5v5M3 16v5h5m13-5v5h-5"/>',
  collapse:'<path d="M3 8h5V3m8 0v5h5M8 21v-5H3m18 0h-5v5"/>',
  file:'<path d="M14 2H5v20h14V7Z"/><path d="M14 2v5h5M8 12h8M8 16h8"/>',
  back:'<path d="m12 5-7 7 7 7M5 12h15"/>',
  refresh:'<path d="M20 11a8 8 0 1 0-2 6M20 4v7h-7"/>',
  right:'<path d="m9 5 7 7-7 7"/>',
  edit:'<path d="m15 4 5 5M4 20l4-1L20 7a2.8 2.8 0 0 0-4-4L4 15Z"/>',
  star:'<path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1.1 6.2-5.6-3-5.6 3 1.1-6.2L3 9.6l6.2-.9Z"/>',
  share:'<path d="M12 16V3m-4 4 4-4 4 4M5 12v8h14v-8"/>',
  up:'<path d="M12 19V5m-5 5 5-5 5 5"/>', down:'<path d="M12 5v14m-5-5 5 5 5-5"/>',
  stop:'<rect x="5" y="5" width="14" height="14" rx="2" fill="currentColor" stroke="none"/>',
  microphone:'<rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10v2a7 7 0 0 0 14 0v-2M12 19v3m-4 0h8"/>',
  attachment:'<path d="m21 11-9 9a6 6 0 0 1-8.5-8.5l10-10a4 4 0 0 1 5.7 5.7l-10 10a2 2 0 0 1-2.8-2.8l9-9"/>',
  image:'<rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="8" cy="8" r="1"/><path d="m3 17 6-6 4 4 3-3 5 5"/>',
  key:'<circle cx="8" cy="8" r="4"/><path d="m11 11 9 9m-4-4 3-3m-6 0 3-3"/>',
  agent:'<rect x="4" y="6" width="16" height="14" rx="4"/><path d="M12 3v3M8 11v2m8-2v2m-8 4h8"/>',
};
const icon = name => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name] || icons.agent}</svg>`;
document.querySelectorAll('[data-icon]').forEach(el => { el.innerHTML = icon(el.dataset.icon); });
const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const kindName = kind => kind === 'claude' ? 'Claude Code' : 'Codex';
const kindBadge = kind => `<span class="agent-badge agent-${kind === 'claude' ? 'claude' : 'codex'}" title="${kindName(kind)}" aria-label="${kindName(kind)}">${kind === 'claude' ? 'Claude' : 'Codex'}</span>`;
const date = t => new Date(t * 1000).toLocaleString('zh-CN', {month:'2-digit', day:'2-digit', hour:'2-digit', minute:'2-digit'});
const size = n => n >= 1048576 ? (n / 1048576).toFixed(1) + ' MiB' : n >= 1024 ? (n / 1024).toFixed(1) + ' KiB' : n + ' B';
const terminal = new Set(['succeeded','failed','cancelled']);
let signedIn = false;
let currentUser = null;
const attachmentDrafts = new Map();
const imageUrls = new Map();
let uploadingAttachments = 0;
let attachmentUploadProgress = null;
const attachmentUploads = new Set();
let state = {devices:[], agents:[], jobs:[], artifacts:[]};
let selected = sessionStorage.getItem('relay-selected') || '';
let deviceFilter = sessionStorage.getItem('relay-device-filter') || '';
let sessionOrganization = sessionStorage.getItem('relay-session-organization') === 'favorites' ? 'favorites' : 'directory';
let activeDirectory = sessionStorage.getItem('relay-active-directory') || '';
let directoryExpanded = true;
let messages = new Map();
let conversationStream = null;
let stateStream = null;
let conversationSaveTimer;
let stateConnected = false, conversationConnected = true;
let suppressedMessages = new Set();
let activeJobs = [];
let toolActivity = [];
let approvals = [];
let refreshing = false, generation = 0, conversationRequest = 0;
let firstMessages = true, sending = false, connected = true, loadingOlder = false;
let toastTimer;
let sessionRows = [], sessionCursor = null, sessionThrough = null, sessionHasMore = false;
let sessionLoading = true, sessionMoreLoading = false, sessionError = false, sessionRevision = 0;
let refreshRequest = 0, refreshPromise = null, searchTimer;
let recentDirectoryRequest = 0, directoryRequest = 0, directoryJob = '', directoryListing = null;
const drafts = new Map();
const sessionSettingsSaving = new Set();
const pendingModels = new Map();
let renameAgentId = '';

function showScreen(id) {
  for (const screen of ['session-loading','login','workspace']) $(screen).hidden = screen !== id;
}

function loadingError() {
  $('session-loading-message').textContent = '暂时无法加载，请重试';
  $('retry-session').hidden = false;
}

function toast(text) {
  $('toast').textContent = text; $('toast').hidden = false;
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { $('toast').hidden = true; }, 5000);
}

async function api(path, body, raw=false) {
  const response = await fetch('/api/' + path, {method:body === undefined ? 'GET' : 'POST',
    headers:{'Content-Type':'application/json','X-Relay-Request':'1'}, credentials:'same-origin',
    ...(body === undefined ? {} : {body:JSON.stringify(body)}), redirect:'error', signal:AbortSignal.timeout(15000)});
  if (!response.ok) {
    const data = await response.json().catch(() => ({}));
    if (response.status === 401 && signedIn) logout(true);
    throw Object.assign(new Error(data.error || `请求失败 (${response.status})`),{status:response.status});
  }
  return raw ? response : response.json();
}

async function logout(localOnly=false) {
  window.RelayVoice?.cancel();
  await window.RelayNotifications?.logout(localOnly);
  if (!localOnly) await fetch('/api/auth/logout',{method:'POST',headers:{'Content-Type':'application/json','X-Relay-Request':'1'},body:'{}'}).catch(()=>{});
  window.RelayVoice?.cancel();
  const cacheOwner = currentUser?.id;
  signedIn = false; currentUser = null; generation++; conversationRequest++;
  clearTimeout(conversationSaveTimer);
  conversationStream?.close(); conversationStream = null; suppressedMessages.clear();
  stateStream?.close(); stateStream = null; stateConnected = false; conversationConnected = true;
  toolActivity = []; window.RelayToolActivity?.clear();
  window.RelayViewCache.clear(cacheOwner);
  pendingModels.clear();
  clearDiagrams();
  closeFilePreview(false);
  clearFilePreviewCache(cacheOwner);
  for (const upload of attachmentUploads) upload.abort();
  for (const key of Object.keys(sessionStorage)) if (key.startsWith('relay-')) sessionStorage.removeItem(key);
  sessionRevision++; refreshRequest++; refreshing = false; sessionRows = []; sessionThrough = sessionCursor = null; sessionHasMore = false; sessionLoading = true; sessionMoreLoading = false; sessionError = false;
  selected = ''; deviceFilter = ''; sessionOrganization = 'directory'; activeDirectory = ''; directoryExpanded = true; drafts.clear(); attachmentDrafts.clear(); imageUrls.clear(); messages.clear(); sessionSettingsSaving.clear(); activeJobs=[]; approvals=[]; renderApprovals(); state={devices:[],agents:[],jobs:[],artifacts:[]};
  showScreen('login');
  $('new-key-secret').textContent = ''; $('new-key').hidden = true;
  $('key-list').replaceChildren(); $('messages').replaceChildren(); $('attachment-list').replaceChildren();
  document.querySelectorAll('dialog[open]').forEach(dialog => dialog.close());
  toggleSidebar(false);
}

function setConnected(value) {
  const changed = connected !== value;
  connected = value;
  $('connection-dot').className = 'dot ' + (value ? 'online' : 'offline');
  $('connection-label').textContent = value ? '已连接' : '连接中断，正在重试';
  // A ready/error event may carry no new data to trigger receiveConversation.
  if (changed) renderHeader();
}

function sessionParameters() {
  const params = new URLSearchParams();
  if (deviceFilter) params.set('device',deviceFilter);
  const query = $('search').value.trim();
  if (query) params.set('q',query);
  params.set('organization',sessionOrganization);
  if (sessionOrganization === 'directory') {
    const directory = directoryScope();
    if (directory) { params.set('directory_device',directory.device_id); params.set('cwd',directory.cwd); }
  }
  return params;
}

function stateParameters() {
  const params = sessionParameters(); params.set('view','web');
  if (filePreview?.watchId && !filePreview.nativeId && !document.hidden) params.set('file_watch',filePreview.watchId);
  if (sessionThrough) params.set('through',sessionThrough);
  const remembered = (sessionOrganization === 'directory' && sessionStorage.getItem('relay-selected-directory:' + activeDirectory)) || (deviceFilter && sessionStorage.getItem('relay-selected-device:' + deviceFilter)) || selected;
  if (remembered && !sessionRows.some(agent=>agent.id===remembered)) params.set('selected',remembered);
  return params;
}

function setStreamConnected(kind,value) {
  if (kind === 'state') stateConnected = value; else conversationConnected = value;
  setConnected(stateConnected && (!selected || conversationConnected));
}

function receiveState(next,cached=false) {
  sessionRows = next.agents;
  sessionCursor = next.next_cursor; sessionHasMore = !!next.has_more;
  sessionLoading = false; sessionError = false;
  state = next;
  if (Object.hasOwn(next,'file_watch')) receiveFilePreviewUpdate(next.file_watch);
  if (sessionOrganization === 'directory') {
    const key = next.active_directory ? directoryKey(next.active_directory) : '';
    if (key !== activeDirectory) { sessionThrough = null; directoryExpanded = true; }
    activeDirectory = key; sessionStorage.setItem('relay-active-directory',key);
  }
  if (next.selected_agent && !state.agents.some(agent => agent.id === next.selected_agent.id)) state.agents = [...state.agents,next.selected_agent];
  if (!cached) setStreamConnected('state',true); showScreen('workspace');
  if (deviceFilter && !state.devices.some(device => device.id === deviceFilter)) {
    deviceFilter = ''; sessionStorage.removeItem('relay-device-filter'); resetSessions(); return;
  }
  renderDeviceFilter(); renderSessions(); renderDevices(); renderFiles(); updateOptions();
  if (!scopedAgents().some(agent => agent.id === selected)) selectAgent(preferredAgent(),false,false);
  renderHeader();
  if (selected) ensureConversationStream();
}

function createStateStream(params,seed,force=false) {
  const current=generation,revision=sessionRevision;
  const stream=new window.RelayStateStream(params,(next,cached)=>{
    if(stateStream===stream && current===generation && revision===sessionRevision && !sessionMoreLoading)receiveState(next,cached);
  },value=>{
    if(stateStream!==stream)return;
    setStreamConnected('state',value);
    if(!value && !stream.value) {
      sessionError=true;sessionLoading=false;renderSessions();
      if(!$('session-loading').hidden)loadingError();
    }
  },()=>{if(stateStream===stream)logout(true);},null,{owner:currentUser?.id,seed,force});
  stream.generation=current;stream.revision=revision;stateStream=stream;return stream;
}

function ensureStateStream() {
  if(!signedIn || refreshing || sessionMoreLoading || document.hidden)return;
  const params=stateParameters();
  if(stateStream?.key===params.toString() && stateStream.generation===generation && stateStream.revision===sessionRevision) {
    stateStream.resume();return;
  }
  const seed=stateStream?.export();stateStream?.close();createStateStream(params,seed);
}

function refresh() {
  if(!signedIn || sessionMoreLoading)return Promise.resolve();
  if(refreshing)return refreshPromise;
  refreshing=true;
  const current=generation,request=++refreshRequest,seed=stateStream?.export();
  stateStream?.close();
  const stream=createStateStream(stateParameters(),seed,true);
  refreshPromise=stream.ready.finally(()=>{
    if(current===generation && request===refreshRequest){refreshing=false;if(!sessionError)ensureStateStream();}
  });
  return refreshPromise;
}

function resetSessions() {
  sessionRevision++; refreshRequest++; refreshing = false;
  sessionRows = []; sessionCursor = sessionThrough = null; sessionHasMore = false;
  sessionLoading = true; sessionMoreLoading = false; sessionError = false;
  $('session-list').scrollTop = 0; renderSessions();
  refresh();
}

async function loadMoreSessions() {
  if (!signedIn || sessionLoading || sessionMoreLoading || (!sessionHasMore && !sessionError)) return;
  if (!sessionCursor) { sessionError = false; refresh(); return; }
  const current = generation, revision = sessionRevision;
  sessionMoreLoading = true; sessionError = false; stateStream?.pause(); renderSessionPager();
  try {
    if (refreshing) await refreshPromise;
    if (current !== generation || revision !== sessionRevision || !sessionCursor) return;
    const params = sessionParameters(); params.set('before',sessionCursor);
    const reply = await api('agents?' + params);
    if (current !== generation || revision !== sessionRevision) return;
    sessionRows = [...new Map([...sessionRows,...reply.agents].map(agent => [agent.id,agent])).values()].sort(newestFirst);
    const active = state.agents.find(agent => agent.id === selected);
    state.agents = [...sessionRows];
    if (active && !state.agents.some(agent => agent.id === active.id)) state.agents.push(active);
    sessionCursor = reply.next_cursor; sessionHasMore = !!reply.has_more;
    const last = sessionRows[sessionRows.length - 1];
    if (last) sessionThrough = activityTime(last) + '|' + last.id;
    renderSessions();
  } catch (error) {
    if (current === generation && revision === sessionRevision) { sessionError = true; toast(error.message); }
  } finally {
    if (current === generation && revision === sessionRevision) { sessionMoreLoading = false; renderSessionPager(); ensureStateStream(); }
  }
}

function renderSessionPager() {
  const button = $('load-more-sessions');
  button.hidden = sessionLoading || (!sessionHasMore && !sessionError) || (sessionOrganization === 'directory' && !directoryExpanded);
  button.disabled = sessionMoreLoading;
  button.textContent = sessionMoreLoading ? '正在加载…' : sessionError ? '加载失败，点击重试' : '加载更多';
}

const directoryKey = entry => JSON.stringify([entry.device_id,entry.cwd]);
function directoryScope() {
  try {
    const value = JSON.parse(activeDirectory);
    return Array.isArray(value) && value.length === 2 && value.every(part => typeof part === 'string') ? {device_id:value[0],cwd:value[1]} : null;
  } catch { return null; }
}
function scopedAgents() {
  const directory = sessionOrganization === 'directory' ? directoryScope() : null;
  return state.agents.filter(agent => (!deviceFilter || agent.device_id === deviceFilter) && (!directory || (agent.device_id === directory.device_id && agent.cwd === directory.cwd)));
}

const activityTime = agent => Number(agent.last_activity || agent.created_at || 0);
const newestFirst = (a,b) => activityTime(b) - activityTime(a) || a.id.localeCompare(b.id);

function preferredAgent() {
  const agents = scopedAgents();
  const remembered = (sessionOrganization === 'directory' && sessionStorage.getItem('relay-selected-directory:' + activeDirectory)) || (deviceFilter && sessionStorage.getItem('relay-selected-device:' + deviceFilter)) || selected;
  return agents.find(agent => agent.id === remembered)?.id || agents.slice().sort(newestFirst)[0]?.id || '';
}

function renderDeviceFilter() {
  const select = $('device-filter');
  const html = `<option value="">全部设备 · ${state.devices.reduce((sum,device) => sum + Number(device.session_count || 0),0)} 个会话</option>` + state.devices.map(device =>
    `<option value="${esc(device.id)}">${esc(device.name)} · ${device.session_count || 0} 个会话 · ${device.online ? '在线' : '离线'}</option>`).join('');
  if (select.dataset.rendered !== html) { select.innerHTML = html; select.dataset.rendered = html; }
  select.value = deviceFilter;
}

function setDeviceFilter(id) {
  deviceFilter = state.devices.some(device => device.id === id) ? id : '';
  activeDirectory = ''; directoryExpanded = true;
  sessionStorage.setItem('relay-device-filter',deviceFilter);
  clearTimeout(searchTimer); $('search').value = '';
  renderDeviceFilter();
  if (deviceFilter && state.agents.find(agent => agent.id === selected)?.device_id !== deviceFilter) selectAgent('',false,false);
  resetSessions();
}

function setSessionOrganization(value) {
  if (!['favorites','directory'].includes(value) || value === sessionOrganization) return;
  sessionOrganization = value; directoryExpanded = true;
  sessionStorage.setItem('relay-session-organization',value);
  const agent = state.agents.find(agent => agent.id === selected);
  if (value === 'directory') activeDirectory = agent ? directoryKey(agent) : '';
  resetSessions();
}

function openSessionDirectory(key) {
  if (key === activeDirectory) { directoryExpanded = !directoryExpanded; renderSessions(); return; }
  if (!state.directories?.some(entry => directoryKey(entry) === key)) return;
  activeDirectory = key; directoryExpanded = true;
  sessionStorage.setItem('relay-active-directory',key);
  resetSessions();
  $('session-items').querySelector('[aria-expanded="true"]')?.scrollIntoView({block:'nearest'});
}

const sessionTitle = agent => agent?.custom_title?.trim() || agent?.title?.trim() || '';
function sessionName(agent) {
  if (sessionTitle(agent)) return sessionTitle(agent);
  const project = String(agent.cwd || '').replace(/\/$/,'').split('/').pop();
  if (agent.origin === 'native') return sessionOrganization === 'directory' ? agent.name || project : project || agent.name;
  const generated = /^(?:codex|claude) · (.+) · [a-z0-9]+$/.exec(agent.name || '');
  return generated ? generated[1] : agent.name;
}

function calendarDay(value) { return Date.UTC(value.getFullYear(),value.getMonth(),value.getDate()); }
function sessionItem(agent,device,now) {
  const timestamp = activityTime(agent), when = new Date(timestamp * 1000);
  const recent = calendarDay(now) - calendarDay(when) <= 86400000;
  const time = when.toLocaleString('zh-CN',recent ? {hour:'2-digit',minute:'2-digit',hour12:false} : {month:'2-digit',day:'2-digit',...(when.getFullYear() === now.getFullYear() ? {} : {year:'numeric'})});
  const fullName = [kindName(agent.kind),sessionTitle(agent),agent.name,device.name,agent.cwd,agent.session_id].filter(Boolean).join(' · ');
  return `<button class="session-item${selected === agent.id ? ' selected' : ''}" data-agent="${esc(agent.id)}" aria-current="${selected === agent.id ? 'true' : 'false'}" title="${esc(fullName)}"><span class="session-item-top">${kindBadge(agent.kind)}<span class="session-name">${esc(sessionName(agent))}</span>${agent.busy ? '<span class="dot busy" title="正在回复"></span>' : ''}</span><span class="session-item-meta">${!deviceFilter ? `<span class="session-device" title="${esc(device.name)} · ${device.online ? '在线' : '离线'}"><span class="dot ${device.online ? 'online' : 'offline'}"></span><span>${esc(device.name)}</span></span>` : ''}<span class="session-preview">${esc(agent.preview || agent.cwd)}</span><time datetime="${when.toISOString()}" title="${esc(when.toLocaleString('zh-CN'))}">${esc(time)}</time></span></button>`;
}

function renderSessions() {
  const query = $('search').value.trim().toLowerCase(), now = new Date();
  const devices = new Map(state.devices.map(device => [device.id,device]));
  const items = [];
  for (const agent of [...sessionRows].sort(newestFirst)) {
    const device = devices.get(agent.device_id);
    if (!device) continue;
    if (sessionOrganization === 'favorites' && !agent.favorite) continue;
    items.push(sessionItem(agent,device,now));
  }
  const empty = sessionLoading ? '<p class="sidebar-empty" role="status">正在加载会话…</p>' : sessionError ? '' : `<p class="sidebar-empty">${query ? '没有匹配的会话。' : sessionOrganization === 'favorites' ? '还没有收藏的会话。打开会话后，点击右上角的星标即可收藏。' : deviceFilter ? '这台设备还没有同步到会话，可先在设备上使用 Codex / Claude Code，或新建会话。' : '还没有会话。连接设备后，会自动发现当前用户各目录下的已有会话。'}</p>`;
  let sections = items.join('');
  if (sessionOrganization === 'directory') {
    const directoryItems = items.join('') || empty;
    sections = (state.directories || []).filter(entry => !deviceFilter || entry.device_id === deviceFilter).map(entry => {
      const key = directoryKey(entry), open = key === activeDirectory && directoryExpanded;
      const path = entry.cwd || '', parts = path.split('/').filter(Boolean), name = parts.pop() || path || '未知目录';
      const device = devices.get(entry.device_id), parent = (parts.length > 2 ? '…/' : '/') + parts.slice(-2).join('/');
      const meta = (!deviceFilter ? `<span class="directory-device">${esc(device?.name)}</span><span>·</span>` : '') + `<span class="directory-parent">${esc(parent)}</span>`;
      return `<section class="directory-group"><button type="button" class="directory-heading" data-directory="${esc(key)}" aria-expanded="${open}" title="${esc((device?.name || '') + ' · ' + path)}">${icon('right')}${icon('folder')}<span class="directory-label"><span class="directory-name">${esc(name)}</span><span class="directory-meta">${meta}</span></span><span class="directory-count">${entry.session_count}</span></button>${open ? `<div class="directory-sessions" data-directory-sessions>${directoryItems}</div>` : ''}</section>`;
    }).join('');
  }
  document.querySelectorAll('[data-organization]').forEach(button => button.setAttribute('aria-pressed',String(button.dataset.organization === sessionOrganization)));
  const list = $('session-items');
  const html = sections || empty, pager = $('load-more-sessions');
  if (list.dataset.rendered !== html) {
    const focused = document.activeElement?.closest('[data-directory]')?.dataset.directory;
    $('session-list').append(pager); list.innerHTML = html; list.dataset.rendered = html;
    (list.querySelector('[data-directory-sessions]') || $('session-list')).append(pager);
    if (focused) [...list.querySelectorAll('[data-directory]')].find(button => button.dataset.directory === focused)?.focus({preventScroll:true});
  }
  renderSessionPager();
}

async function saveSessionSettings(id,settings) {
  if (sessionSettingsSaving.has(id)) return false;
  const account = generation;
  sessionSettingsSaving.add(id); renderHeader();
  try {
    const reply = await api(`agents/${encodeURIComponent(id)}/settings`,settings);
    if (account !== generation || !signedIn) return false;
    // Discard reads started before the write so they cannot restore stale names.
    sessionRevision++; refreshRequest++; refreshing = false; conversationRequest++;
    sessionMoreLoading = false;
    const apply = agent => agent.id === reply.id ? {...agent,custom_title:reply.custom_title,favorite:reply.favorite,model:reply.model} : agent;
    state.agents = state.agents.map(apply); sessionRows = sessionRows.map(apply);
    if (sessionOrganization === 'favorites') sessionRows = sessionRows.filter(agent => agent.favorite);
    renderSessions(); renderHeader();
    return true;
  } finally {
    if (account === generation) { sessionSettingsSaving.delete(id); renderHeader(); }
  }
}
$('favorite-session').addEventListener('click',async () => {
  const agent = state.agents.find(agent => agent.id === selected);
  if (!agent) return;
  try { if (await saveSessionSettings(agent.id,{favorite:!agent.favorite})) await refresh(); }
  catch(error) { toast(error.message); }
});
$('rename-session').addEventListener('click',() => {
  const agent = state.agents.find(agent => agent.id === selected);
  if (!agent) return;
  renameAgentId = agent.id;
  $('session-title').value = sessionTitle(agent) || agent.name || '';
  $('session-title').placeholder = agent.title || agent.name || '会话名称';
  $('rename-dialog').showModal(); $('session-title').select();
});
$('rename-form').addEventListener('submit',event => {
  event.preventDefault();
  const id = renameAgentId, title = $('session-title').value;
  submit(event.currentTarget,async () => {
    if (await saveSessionSettings(id,{custom_title:title})) {
      if (renameAgentId === id) $('rename-dialog').close();
      await refresh();
    }
  });
});

function selectAgent(id,closeSidebar=true,load=true) {
  window.RelayVoice?.cancel();
  closeFilePreview(false);
  if (selected) { drafts.set(selected, $('prompt').value); sessionStorage.setItem('relay-draft:' + selected, $('prompt').value); }
  saveConversationView();clearTimeout(conversationSaveTimer);
  conversationStream?.close(); conversationStream = null; suppressedMessages.clear();
  setStreamConnected('conversation',false);
  selected = id; conversationRequest++; messages = new Map(); activeJobs = []; approvals = []; renderApprovals(); firstMessages = true;
  toolActivity = []; window.RelayToolActivity?.clear();
  $('messages').replaceChildren(); $('new-messages').hidden = true; $('load-older').hidden = true;
  $('prompt').value = drafts.get(id) ?? sessionStorage.getItem('relay-draft:' + id) ?? '';
  sessionStorage.setItem('relay-selected', id);
  const agent = state.agents.find(agent => agent.id === id);
  if (agent) {
    sessionStorage.setItem('relay-selected-device:' + agent.device_id,id);
    sessionStorage.setItem('relay-selected-directory:' + directoryKey(agent),id);
  }
  $('thread').hidden = !id; $('empty-conversation').hidden = !!id;
  renderSessions(); renderHeader(); if (closeSidebar) toggleSidebar(false);
  if (id && load) loadConversation().catch(error => toast(error.message));
}

function renderHeader() {
  const agent = state.agents.find(a => a.id === selected);
  $('share-conversation').hidden = !agent;
  $('session-files').hidden = !agent;
  const device = state.devices.find(d => d.id === agent?.device_id);
  const filteredDevice = state.devices.find(d => d.id === deviceFilter);
  $('empty-description').textContent = filteredDevice ? `${filteredDevice.name} 还没有同步到会话。可在这台设备上新建会话，或切换其他设备。` : '选择已有会话，或在任意设备上新建会话。';
  $('thread').hidden = !agent; $('empty-conversation').hidden = !!agent;
  $('conversation-title').textContent = sessionTitle(agent) || agent?.name || '会话';
  $('conversation-title').title = sessionTitle(agent) || agent?.name || '';
  $('rename-session').disabled = !agent || sessionSettingsSaving.has(selected);
  $('favorite-session').hidden = !agent;
  $('favorite-session').disabled = sessionSettingsSaving.has(selected);
  $('favorite-session').setAttribute('aria-pressed',String(!!agent?.favorite));
  $('favorite-session').setAttribute('aria-label',agent?.favorite ? '取消收藏' : '收藏会话');
  $('favorite-session').title = agent?.favorite ? '取消收藏' : '收藏会话';
  $('conversation-kind').textContent = agent ? kindName(agent.kind) : '';
  $('conversation-kind').className = `agent-badge agent-${agent?.kind === 'claude' ? 'claude' : 'codex'}`;
  $('conversation-kind').hidden = !agent;
  $('conversation-meta').textContent = agent ? `${agent.device_name} · ${agent.cwd}` : '';
  $('conversation-meta').title = agent?.cwd || '';
  const running = activeJobs.some(j => ['running','cancelling'].includes(j.status));
  const busy = running || agent?.busy;
  window.RelayToolActivity?.update(toolActivity,{active:!!busy,online:!!device?.online && connected,supported:!!device?.capabilities.tool_activity});
  const readOnly = agent && agent.controllable !== undefined && !agent.controllable;
  const upgradeRequired = agent && !device?.capabilities.unlimited_tasks;
  $('conversation-status').innerHTML = agent ? `<span class="dot ${device?.online && connected ? busy ? 'busy' : 'online' : 'offline'}"></span>${!connected ? '连接中断' : !device?.online ? '设备离线' : approvals.length ? '等待审批' : busy ? '正在回复' : '在线'}` : '';
  const permissionCapable = device?.capabilities[agent?.kind + '_permissions'];
  const mode = $('permission-mode'), capable = permissionCapable && device?.capabilities.writable;
  mode.hidden = !agent;
  mode.options[0].textContent = device?.capabilities.writable ? '设备默认 · 可写' : '设备默认 · 只读';
  mode.options[1].disabled = mode.options[2].disabled = !capable;
  const modeKey = 'relay-permission-mode:' + selected;
  let savedMode = sessionStorage.getItem(modeKey) || 'full';
  // "device" was the old implicit default. Treat that legacy value as
  // unset once, while preserving a device choice made after this change.
  if (savedMode === 'device' && sessionStorage.getItem(modeKey + ':explicit') !== '1') savedMode = 'full';
  mode.value = capable && ['device','ask','full'].includes(savedMode) ? savedMode : 'device';
  mode.title = !permissionCapable ? '请升级目标设备 Relay 至 0.6.0 并重启后台进程' : !device?.capabilities.writable ? '请先在目标设备启用 --allow-agent-writes' : '执行权限从下一条消息生效';
  $('permission-note').hidden = mode.hidden || mode.value === 'device';
  $('permission-note').textContent = mode.value === 'full' ? '完全访问：允许以设备用户权限访问文件和网络，不再逐项审批。仅对随后发送的消息生效。' : (agent?.kind === 'claude' ? '按需审批：遵循 Claude 本机权限规则，需要确认的工具调用会显示在此处。' : '按需审批：项目内操作可直接执行，需要额外权限时在此确认。');
  $('permission-control').hidden = mode.hidden;
  $('permission-label').textContent = {full:'完全访问',ask:'按需审批',device:'设备默认'}[mode.value];
  $('permission-control').title = capable && mode.value !== 'device' ? $('permission-note').textContent : mode.title;
  const model = pendingModels.get(selected) ?? agent?.model ?? '';
  renderModelOptions('session-model',device,agent?.kind,model);
  $('model-control').hidden = !agent;
  $('session-model').disabled ||= sessionSettingsSaving.has(selected);
  $('model-label').textContent = $('session-model').selectedOptions[0]?.textContent || '默认模型';
  $('model-control').title = !device?.capabilities.model_selection ? '请升级目标设备 Relay 至 0.7.5 并重启，以选择模型' : busy ? '正在回复中追加消息会沿用当前模型；所选模型从下一轮生效' : '从下一条消息生效；默认模型沿用 Agent 自己的设置';
  $('prompt').disabled = !agent || !!readOnly;
  resizePrompt();
  $('send-button').disabled = !!window.RelayVoice?.active() || sending || sessionSettingsSaving.has(selected) || uploadingAttachments > 0 || !agent || readOnly || upgradeRequired || (!$('prompt').value.trim() && !(attachmentDrafts.get(selected)?.length));
  window.RelayVoice?.render();
  $('attach-image').disabled = sending || uploadingAttachments > 0 || !agent || readOnly || !(device?.capabilities.image_input || device?.capabilities.file_input);
  $('image-input').disabled = $('attach-image').disabled;
  $('attach-image').title = device?.capabilities.file_input ? '添加附件（单文件最大 1 GiB，每条最多 8 个，合计 2 GiB）' : device?.capabilities.image_input ? '可添加图片；发送其他文件需升级目标设备 Relay 至 0.6.9 并重启' : '请升级目标设备 Relay 至 0.6.9 并重启，以发送附件';
  renderUploadProgress();
  renderAttachments();
  $('stop-generation').hidden = !activeJobs.some(j => j.status === 'running');
  const queued = activeJobs.filter(j => j.status === 'queued').length;
  const reason = {outside_roots:'设备端仍是旧版本，请更新 CLI 并重启后台进程。',cwd_missing:'工作目录已不存在。',cli_missing:'设备上未检测到对应的 Agent CLI。'};
  $('queue-hint').textContent = !agent ? '' : readOnly ? '仅可查看 · ' + (reason[agent.control_reason] || '当前会话无法远程操作。') : upgradeRequired ? '请将目标设备 Relay 升级至 0.6.1 并重启后台进程，以取消旧版执行时限。' : !connected ? '连接恢复后会自动同步，输入的内容会保留。' : !device?.online ? '设备离线，发送的消息将在上线后执行。' : queued ? `${queued} 条消息等待执行，将按顺序继续对话。` : agent.external_busy ? '当前会话正在另一端回复，可以继续追加消息。' : '';
}

let promptSize = null;
function resizePrompt() {
  const prompt = $('prompt');
  const width = prompt.clientWidth;
  if (!width || (promptSize?.width === width && promptSize.value === prompt.value)) return;
  promptSize = {width, value:prompt.value};
  prompt.style.height = 'auto';
  prompt.style.height = prompt.scrollHeight + 'px';
}

function receiveConversation(reply, before, snapshot=false) {
  const scroller = $('message-scroll');
  const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 100;
  const oldHeight = scroller.scrollHeight, oldTop = scroller.scrollTop;
  let changed = false;
  let incoming=reply.messages;
  if (snapshot && reply.metadata.message_ids) {
    const ids = new Set(reply.metadata.message_ids);
    for (const id of messages.keys()) if (!ids.has(id)) { messages.delete(id); changed = true; }
    // After a long disconnect, cached history and the latest page may have a gap.
    // Reset to the new page so pagination can recover every intervening message.
    const loaded = new Set([...messages.keys(),...reply.messages.map(message => message.id)]);
    let started = false,lastGap=-1,index=0;
    for (const id of ids) {
      if (loaded.has(id)) started = true;
      else if (started) lastGap=index;
      index++;
    }
    if(lastGap>=0) {
      const suffix=new Set([...ids].slice(lastGap+1));
      incoming=incoming.filter(message=>suffix.has(message.id));
      messages.clear();firstMessages=true;changed=true;
    }
  }
  for (const id of reply.removed_ids || reply.suppressed_message_ids || []) suppressedMessages.add(id);
  for (const id of suppressedMessages) { if (messages.delete(id)) changed = true; }
  for (let message of incoming) {
    if (before && suppressedMessages.has(message.id)) continue;
    if (before) message = conversationStream?.known.get(message.id) || message;
    suppressedMessages.delete(message.id);
    if (JSON.stringify(messages.get(message.id)) !== JSON.stringify(message)) changed = true;
    messages.set(message.id,message);
  }
  const metadata = reply.metadata || reply;
  if (!before && Object.hasOwn(metadata,'active_jobs')) activeJobs = metadata.active_jobs;
  if (!before && Object.hasOwn(metadata,'approvals')) approvals = metadata.approvals || [];
  if (!before && Object.hasOwn(metadata,'tool_activity')) toolActivity = metadata.tool_activity || [];
  if (before || firstMessages) $('load-older').hidden = !metadata.has_more;
  renderMessages(); renderApprovals(); renderHeader();
  if (before) scroller.scrollTop = oldTop + scroller.scrollHeight - oldHeight;
  else if (!loadingOlder && (firstMessages || atBottom)) scrollBottom();
  else if (changed) $('new-messages').hidden = false;
  firstMessages = false;
}

function saveConversationView() {
  if(!selected || conversationStream?.agent!==selected || !conversationStream.initialized || !conversationStream.cursor)return;
  const value=conversationStream.export();
  value.ui={scrollTop:$('message-scroll').scrollTop,hasMore:!$('load-older').hidden,newMessages:!$('new-messages').hidden,suppressed:[...suppressedMessages]};
  window.RelayViewCache.put(currentUser?.id,'conversation',selected,value);
}
function scheduleConversationSave() {
  clearTimeout(conversationSaveTimer);conversationSaveTimer=setTimeout(saveConversationView,150);
}
function ensureConversationStream() {
  if(!selected || !signedIn)return null;
  if(conversationStream?.agent===selected)return conversationStream;
  saveConversationView();conversationStream?.close();
  const id=selected,current=generation;
  const stream=new window.RelayConversationStream(id,(reply,snapshot)=>{
    if(conversationStream===stream && selected===id && generation===current)receiveConversation(reply,false,snapshot);
  },value=>{
    if(conversationStream===stream && selected===id && generation===current)setStreamConnected('conversation',value);
  },()=>{if(generation===current)logout(true);},{owner:currentUser?.id,onSave:()=>{
    if(conversationStream===stream)scheduleConversationSave();
  },onRestore:cached=>{
    if(conversationStream!==stream || selected!==id || generation!==current)return;
    suppressedMessages=new Set(cached.ui?.suppressed || []);
    receiveConversation({messages:cached.messages,metadata:cached.metadata},false);
    if(cached.ui) {
      $('load-older').hidden=!cached.ui.hasMore;$('new-messages').hidden=!cached.ui.newMessages;
      requestAnimationFrame(()=>{if(conversationStream===stream)$('message-scroll').scrollTop=cached.ui.scrollTop;});
    }
  }});
  conversationStream=stream;
  if(document.hidden)stream.pause();return stream;
}

async function loadConversation(before) {
  if (!selected || !signedIn) return;
  if (!before) {
    const stream = ensureConversationStream();
    if (stream) await stream.ready;
    for (const id of suppressedMessages) messages.delete(id);
    renderMessages();
    return;
  }
  const id = selected, current = generation, request = ++conversationRequest;
  const reply = await api(`agents/${encodeURIComponent(id)}/messages${before ? '?before=' + encodeURIComponent(before) : ''}`);
  if (selected !== id || generation !== current || request !== conversationRequest) return;
  conversationStream?.remember(reply.messages,reply.message_versions);
  receiveConversation(reply,before);
  scheduleConversationSave();
}

function renderApprovals() {
  const container = $('approval-list');
  const signature = JSON.stringify(approvals);
  if (container.dataset.signature === signature) return;
  container.dataset.signature = signature;
  container.hidden = !approvals.length;
  container.innerHTML = approvals.map(approval => {
    const details = approval.details;
    const title = approval.method === 'claude/tool/requestApproval' ? `允许 Claude 使用 ${details.tool_name || '工具'}？` : {'item/commandExecution/requestApproval':'允许执行此操作？','item/fileChange/requestApproval':'允许修改这些文件？','item/permissions/requestApproval':'允许本轮使用这些权限？'}[approval.method] || '需要你的审批';
    const preview = details.command || details.item?.command || details.input?.command || '';
    const extra = {};
    for (const key of ['grantRoot','networkApprovalContext','additionalPermissions','permissions']) if (details[key]) extra[key] = details[key];
    if (details.item?.changes) extra.changes = details.item.changes;
    if (details.input) extra.input = details.input;
    if (details.blocked_path) extra.blocked_path = details.blocked_path;
    const options = details.availableDecisions;
    const canAccept = !options?.length || options.includes('accept');
    return `<section class="approval-card"><strong>${esc(title)}</strong>${details.reason ? `<p>${esc(details.reason)}</p>` : ''}${details.cwd ? `<p class="approval-cwd">${esc(details.cwd)}</p>` : ''}${preview ? `<pre>${esc(preview)}</pre>` : ''}${Object.keys(extra).length ? `<details${preview ? '' : ' open'}><summary>权限与变更详情</summary><pre>${esc(JSON.stringify(extra,null,2))}</pre></details>` : ''}<div class="approval-actions"><button type="button" class="button secondary" data-approval="${esc(approval.id)}" data-job="${esc(approval.job_id)}" data-decision="decline">拒绝</button>${canAccept ? `<button type="button" class="button primary" data-approval="${esc(approval.id)}" data-job="${esc(approval.job_id)}" data-decision="accept">允许此次操作</button>` : '<span>此请求不支持单次允许，请在本机处理。</span>'}</div></section>`;
  }).join('');
}

$('permission-mode').addEventListener('change',() => {
  if (selected) {
    const key = 'relay-permission-mode:' + selected;
    sessionStorage.setItem(key,$('permission-mode').value);
    sessionStorage.setItem(key + ':explicit','1');
  }
  renderHeader();
});
$('session-model').addEventListener('change',async () => {
  const id = selected, model = $('session-model').value, account = generation;
  if (!id) return;
  pendingModels.set(id,model);
  try { await saveSessionSettings(id,{model}); }
  catch(error) { toast(error.message); }
  finally { if (account === generation) { pendingModels.delete(id); renderHeader(); } }
});
$('approval-list').addEventListener('click',async event => {
  const button = event.target.closest('[data-approval]');
  if (!button) return;
  const card = button.closest('.approval-card');
  card.querySelectorAll('button').forEach(el => { el.disabled = true; });
  try {
    await api(`jobs/${encodeURIComponent(button.dataset.job)}/approvals/${encodeURIComponent(button.dataset.approval)}`,{decision:button.dataset.decision});
    await loadConversation();
  } catch(error) {
    toast(error.message); card.querySelectorAll('button').forEach(el => { el.disabled = false; });
  }
});

// HTML stays literal; model output cannot introduce page elements or scripts.
const markdown = window.markdownit({html:false, breaks:true, linkify:true}).disable('image');
markdown.use(markdownMath);
const validateMarkdownLink = markdown.validateLink.bind(markdown);
markdown.validateLink = href => validateMarkdownLink(href) || !!localFileLink(href);
markdown.renderer.rules.link_open = (tokens, index, options, env, renderer) => {
  const file = localFileLink(tokens[index].attrGet('href'),env.fileContext);
  if (file && env.fileContext?.deviceId) {
    tokens[index].attrSet('href','#file-preview');
    tokens[index].attrSet('data-file-link',JSON.stringify(file));
    tokens[index].attrSet('title',file.path);
    return renderer.renderToken(tokens,index,options);
  }
  tokens[index].attrSet('target','_blank');
  tokens[index].attrSet('rel','noopener noreferrer');
  return renderer.renderToken(tokens,index,options);
};
markdown.renderer.rules.code_inline = (tokens,index,options,env) => {
  const text=tokens[index].content, link=env.fileContext?.deviceId && pathFromCode(text,env.fileContext);
  const code='<code>'+esc(text)+'</code>';
  return link ? '<a href="#file-preview" data-file-link="'+esc(JSON.stringify(link))+'" title="'+esc(link.path)+'">'+code+'</a>' : code;
};
markdown.renderer.rules.fence = (tokens, index, options, env) => {
  const token = tokens[index];
  const language = token.info.trim().split(/\s+/)[0];
  if (language.toLowerCase() === 'mermaid') { const diagram = diagramFence(token,env); if (diagram) return diagram; }
  return `<div class="code-block"><div class="code-heading"><span>${esc(language)}</span><button type="button" data-copy-code>复制</button></div><pre><code>${esc(token.content)}</code></pre></div>`;
};
markdown.renderer.rules.table_open = () => '<div class="markdown-table-wrap" tabindex="0" role="region" aria-label="表格"><table class="markdown-table">';
markdown.renderer.rules.table_close = () => '</table></div>\n';
// Table alignment uses classes so it also works under the page's strict CSP.
for (const tag of ['th_open','td_open']) markdown.renderer.rules[tag] = (tokens, index, options, env, renderer) => {
  const token = tokens[index], alignment = /^text-align:(left|center|right)$/.exec(token.attrGet('style') || '');
  if (alignment) {
    token.attrs = token.attrs.filter(([name]) => name !== 'style');
    token.attrSet('class','markdown-align-' + alignment[1]);
  }
  return renderer.renderToken(tokens,index,options);
};
function richText(text, fileContext) { const source = String(text); return markdown.render(source,{fileContext,source}); }

function renderMessages() {
  const container = $('messages'), agent = state.agents.find(a => a.id === selected);
  // A running task can span several user instructions. Sort each native
  // assistant message globally before grouping adjacent replies for display.
  const timeline = [];
  for (const message of messages.values()) {
    if (message.role === 'assistant' && !message.content && message.status === 'queued') continue;
    const segments = message.role === 'assistant' && message.segments?.length ? message.segments : null;
    if (segments) segments.forEach((segment,index) => timeline.push({message,start:segment.start,
      content:message.content.slice(segment.start,segment.end),created_at:segment.created_at,last:index === segments.length-1}));
    else timeline.push({message,start:0,content:message.content,created_at:message.created_at,last:true});
  }
  timeline.sort((a,b) => a.created_at-b.created_at || a.message.id.localeCompare(b.message.id) || a.start-b.start);
  const visible = [], represented = new Set();
  for (const entry of timeline) {
    let row = visible[visible.length-1];
    if (!row || row.source.id !== entry.message.id) {
      const first = !represented.has(entry.message.id); represented.add(entry.message.id);
      row = {id:first ? entry.message.id : entry.message.id+':part:'+entry.start,source:entry.message,parts:[],last:false};
      visible.push(row);
    }
    row.parts.push({content:entry.content,created_at:entry.created_at}); row.last ||= entry.last;
  }
  const existing = new Map([...container.children].map(node => [node.dataset.id,node]));
  let cursor = container.firstElementChild;
  for (const row of visible) {
    const message = {...row.source,id:row.id,content:row.parts.map(part => part.content || '').join('\n'),segments:null,
      status:row.last ? row.source.status : 'succeeded',error:row.last ? row.source.error : null,diagnostics:row.last ? row.source.diagnostics : ''};
    let node = existing.get(message.id);
    if (!node) { node = document.createElement('article'); node.dataset.id = message.id; }
    const signature = JSON.stringify([message,row.parts,agent?.kind,agent?.device_id,agent?.cwd]);
    if (node.dataset.signature !== signature) {
      node.className = 'message ' + message.role;
      node.dataset.jobId = message.job_id || '';
      const writerConflict = message.role === 'assistant' && message.status === 'failed' && agent?.kind === 'codex' && [message.content,message.diagnostics].some(value=>value?.includes('already has an active writer'));
      const error = writerConflict && message.error?.includes('exit status') ? '更新并重启目标设备的 Relay 后，可通过 Codex 共享服务继续。若设备未提供共享服务，请先在本机退出这个会话再发送。' : message.error;
      const parts = writerConflict ? [message] : row.parts;
      const body = parts.map(part => {
        let text;
        if (writerConflict) text = `<p class="session-conflict">本次指令未执行：原会话仍由本机 Codex 持有。</p>${message.content ? `<details class="execution-details"><summary>技术详情</summary><pre>${esc(message.content)}</pre></details>` : ''}`;
        else if (part.content) text = message.role === 'user' ? esc(part.content) : richText(part.content,{deviceId:agent?.device_id,base:agent?.cwd});
        else if (['running','cancelling'].includes(message.status)) text = `<span class="typing">${message.status === 'cancelling' ? '正在停止…' : '正在回复…'}</span>`;
        else text = message.status === 'failed' ? '' : message.status === 'cancelled' ? '已停止。' : '本轮已结束，没有文本输出。';
        if (message.role === 'user' && message.images?.length) text += `<div class="message-images">${message.images.map(img => `<a href="/api/images/${encodeURIComponent(img.id)}" data-view-image="${esc(img.id)}" target="_blank" rel="noopener noreferrer"><img data-image-id="${esc(img.id)}" alt="${esc(img.name)}" loading="lazy" crossorigin="anonymous" referrerpolicy="no-referrer"></a>`).join('')}</div>`;
        if (message.role === 'user' && message.files?.length) text += `<div class="message-files">${message.files.map(file=>`<div class="file-share-card"><a class="file-attachment" href="/api/attachments/${encodeURIComponent(file.id)}" target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer" title="下载 ${esc(file.name)}"><span class="attachment-name">${esc(file.name)}</span><small>${size(file.size)} · 下载</small></a><div class="file-card-actions"><a href="/file#${encodeURIComponent(file.id)}" target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer" title="新页面预览">预览</a><button type="button" data-share-file="${esc(file.id)}" data-share-name="${esc(file.name)}">分享</button></div></div>`).join('')}</div>`;
        if (message.role === 'user') return `<div class="message-body">${text}</div>`;
        return `<section class="message-part"><div class="message-byline">${icon('agent')}<span>${kindName(agent?.kind)}</span><time>${date(part.created_at)}</time></div><div class="message-body">${text}</div></section>`;
      }).join('');
      const queued = message.role === 'user' && message.status === 'queued';
      setMessageMarkup(node,`${body}${queued ? `<div class="message-state">等待执行 <button data-cancel="${esc(message.job_id)}">取消</button></div>` : ''}${message.role === 'assistant' && message.content && ['running','cancelling'].includes(message.status) ? '<div class="message-state"><span class="dot busy"></span>正在回复</div>' : ''}${message.role === 'assistant' && error ? `<div class="message-error">${esc(error)}</div>` : ''}${message.role === 'assistant' && message.diagnostics ? `<details class="execution-details"><summary>执行日志</summary><pre>${esc(message.diagnostics)}</pre></details>` : ''}`);
      node.dataset.signature = signature;
    }
    if (node !== cursor) container.insertBefore(node,cursor);
    cursor = node.nextElementSibling;
    existing.delete(message.id);
  }
  for (const node of existing.values()) node.remove();
  loadImages(container);
  renderMath(container);
  renderDiagrams(container);
  $('thread-empty').hidden = visible.length > 0;
  if (filePreview?.mode === 'session') renderSessionFiles(filePreview);
}

function scrollBottom() {
  $('message-scroll').scrollTop = $('message-scroll').scrollHeight;
  $('new-messages').hidden = true;
}

function options(id, values) {
  const select = $(id), old = select.value;
  const html = '<option value="">选择设备</option>' + values.map(d => `<option value="${esc(d.id)}">${esc(d.name)}${d.online ? '' : '（离线）'}</option>`).join('');
  if (select.dataset.options === html) return;
  select.innerHTML = html; select.dataset.options = html;
  if (values.some(d => d.id === old)) select.value = old;
  else if (values.length) select.value = values[0].id;
}
function renderModelOptions(id,device,kind,value='') {
  const select = $(id), supported = !!device?.capabilities.model_selection;
  const models = device?.capabilities.models?.[kind] || [];
  const choices = [{id:'',name:'默认模型'},...models.filter(model => model.id && model.id !== 'default')];
  if (value && !choices.some(model => model.id === value)) choices.push({id:value,name:value});
  const html = choices.map(model => `<option value="${esc(model.id)}">${esc(model.name || model.id)}</option>`).join('');
  if (select.dataset.options !== html) { select.innerHTML = html; select.dataset.options = html; }
  select.value = value;
  select.disabled = !supported;
}
function renderNewSessionModel() {
  const device = state.devices.find(d => d.id === $('agent-device').value), kind = $('agent-kind').value;
  const key = device?.id + ':' + kind, select = $('agent-model');
  const value = select.dataset.key === key ? select.value : '';
  select.dataset.key = key;
  renderModelOptions('agent-model',device,kind,value);
  $('agent-model-help').textContent = !device?.capabilities.model_selection ? '升级设备端 Relay 至 0.7.5 后可选择模型。' : !(device?.capabilities.models?.[kind]?.length) ? '正在读取目标设备的模型列表；默认模型仍可正常使用。' : '默认模型沿用 Agent 自己的设置，可在会话中切换。';
}
function updateOptions() { options('agent-device',state.devices); options('file-device',state.devices); if ($('agent-dialog').open) renderNewSessionModel(); }

function renderDevices() {
  $('device-count').textContent = state.devices.length;
  $('device-list').innerHTML = state.devices.map(d => `<div class="device-entry"><div class="device-entry-heading"><span class="dot ${d.online ? 'online' : 'offline'}"></span>${esc(d.name)}<small>${d.online ? '在线' : '离线'} · ${d.capabilities.discovery_scope === 'user' ? '整机发现' : '目录发现'}</small></div><p class="device-roots">${d.capabilities.access_scope === 'user' ? '可访问当前系统用户可用的所有目录' : '请升级设备端 CLI'}</p><div class="device-entry-actions"><span>${d.session_count || 0} 个会话</span><button class="button secondary" data-view-device="${esc(d.id)}">查看会话</button></div></div>`).join('') || '<p class="sidebar-empty">还没有连接设备。</p>';
}

function renderFiles() {
  const pending = state.jobs.filter(j => j.kind === 'file_read' && j.status !== 'succeeded');
  $('file-list').innerHTML = pending.slice(0,5).map(j => `<div class="file-entry"><div><span class="file-entry-name">${esc(j.payload.path)}</span><small class="${j.status === 'failed' ? 'error' : ''}">${esc(j.error || ({queued:'等待设备上线或领取',running:'正在取回…',cancelling:'正在取消…',cancelled:'已取消'}[j.status]) || j.status)}</small></div>${!terminal.has(j.status) ? `<button class="button secondary" data-cancel="${esc(j.id)}">取消</button>` : ''}</div>`).join('') + state.artifacts.map(f => `<div class="file-entry"><div><a class="file-entry-name" href="/file#${encodeURIComponent(f.id)}" target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer" title="新页面预览">${esc(f.name)}</a><small>${size(f.size)} · ${date(f.created_at)}</small></div><button class="button secondary" data-share-file="${esc(f.id)}" data-share-name="${esc(f.name)}">分享</button><button class="button secondary" data-download="${esc(f.id)}">下载</button></div>`).join('');
}

async function downloadFile(id) {
  const file = state.artifacts.find(f => f.id === id);
  if (!file) throw new Error('文件尚未同步，请稍后重试');
  const account = generation, artifact = await readArtifact(id,file);
  if (account === generation && signedIn) saveArtifact(artifact);
}

function toggleSidebar(open) { $('sidebar').classList.toggle('open',open); $('sidebar-backdrop').hidden = !open; }
function currentDevice() { return deviceFilter || (sessionOrganization === 'directory' ? directoryScope()?.device_id : '') || state.agents.find(a => a.id === selected)?.device_id || state.devices[0]?.id || ''; }
function newSession() {
  if (!state.devices.length) { $('devices-dialog').showModal(); return; }
  updateOptions(); $('agent-device').value = currentDevice(); $('agent-model').dataset.key = ''; renderNewSessionModel(); suggestDirectory(); $('agent-dialog').showModal();
}
async function suggestDirectory() {
  cancelDirectoryBrowse(); $('directory-browser').hidden = true;
  const request = ++recentDirectoryRequest, account = generation;
  const device = state.devices.find(d => d.id === $('agent-device').value);
  const directory = sessionOrganization === 'directory' ? directoryScope() : null;
  const current = state.agents.find(a => a.id === selected && a.device_id === device?.id);
  $('recent-agent-directories').hidden = true;
  if (!device) return;
  $('agent-cwd').value = (directory?.device_id === device.id ? directory.cwd : '') || current?.cwd || device.capabilities.home || device.roots[0] || '';
  $('agent-kind').value = device.capabilities.codex ? 'codex' : 'claude';
  $('browse-agent-directory').disabled = !device.online || !device.capabilities.directory_browser;
  $('directory-help').textContent = !device.online ? '设备离线，可选择最近目录或直接输入路径。' : !device.capabilities.directory_browser ? '升级目标设备 CLI 至 0.6.8 后可浏览文件夹，也可直接输入路径。' : '';
  try {
    const reply = await api('directories?' + new URLSearchParams({device:device.id}));
    if (request !== recentDirectoryRequest || generation !== account) return;
    $('recent-directory-items').innerHTML = reply.directories.slice(0,8).map(entry => {
      const path = entry.cwd, name = path.replace(/\/$/,'').split('/').pop() || '/';
      return `<button type="button" class="recent-directory" data-recent-directory="${esc(path)}" title="${esc(path)}">${icon('folder')}<span><strong>${esc(name)}</strong><small>${esc(path)}</small></span></button>`;
    }).join('');
    $('recent-agent-directories').hidden = !reply.directories.length;
  } catch(error) {
    if (request === recentDirectoryRequest && generation === account) $('directory-help').textContent = '最近目录暂时无法加载，可直接输入路径。';
  }
}
function cancelDirectoryBrowse() {
  directoryRequest++;
  const id = directoryJob; directoryJob = '';
  if (id && signedIn) api(`jobs/${encodeURIComponent(id)}/cancel`,{}).catch(() => {});
}
async function browseDirectory(path,more=false) {
  cancelDirectoryBrowse();
  const request = directoryRequest, account = generation, device = $('agent-device').value;
  $('directory-browser').hidden = false;
  $('directory-status').textContent = '正在读取目录…';
  $('choose-directory').disabled = true; $('directory-more').hidden = true;
  if (!more) { directoryListing = null; $('directory-entries').replaceChildren(); $('directory-current').textContent = path; }
  const active = () => request === directoryRequest && account === generation && $('agent-dialog').open;
  let id;
  try {
    const job = await api('jobs',{kind:'directory_list',device,path,after:more ? directoryListing?.next_cursor || '' : ''});
    id = job.id;
    if (!active()) { api(`jobs/${encodeURIComponent(id)}/cancel`,{}).catch(() => {}); return; }
    directoryJob = id;
    const deadline = Date.now() + 20000;
    let result = job;
    while (!terminal.has(result.status)) {
      await new Promise(resolve => setTimeout(resolve,350));
      if (!active()) return;
      if (Date.now() > deadline) throw new Error('读取目录超时，请确认设备在线后重试。');
      result = await api(`jobs/${encodeURIComponent(id)}`);
    }
    if (!active()) return;
    directoryJob = '';
    if (result.status !== 'succeeded') throw new Error(result.error || '无法读取此目录');
    directoryListing = JSON.parse(result.output);
    $('directory-current').textContent = directoryListing.path;
    $('directory-parent').disabled = directoryListing.parent === directoryListing.path;
    const rows = directoryListing.entries.map(name => {
      const child = directoryListing.path.replace(/\/$/,'') + '/' + name;
      return `<button type="button" class="directory-entry" data-directory-path="${esc(child)}" title="${esc(child)}">${icon('folder')}<span>${esc(name)}</span>${icon('right')}</button>`;
    }).join('');
    $('directory-entries').insertAdjacentHTML('beforeend',rows);
    $('directory-status').textContent = !$('directory-entries').children.length ? '此目录没有子文件夹，可直接使用。' : '';
    $('directory-more').hidden = !directoryListing.next_cursor;
    $('choose-directory').disabled = false;
  } catch(error) {
    if (active()) {
      if (id) api(`jobs/${encodeURIComponent(id)}/cancel`,{}).catch(() => {});
      directoryJob = ''; $('directory-status').textContent = error.message;
    }
  }
}
async function submit(form, action) {
  const button = form.querySelector('button[type=submit]'); button.disabled = true;
  try { await action(); } catch(error) { toast(error.message); }
  finally { button.disabled = false; }
}

$('logout').addEventListener('click',() => logout());
$('search').addEventListener('input',() => {
  clearTimeout(searchTimer);
  // Invalidate pending responses immediately, before the debounce expires.
  sessionRevision++; refreshRequest++; refreshing = false;
  sessionRows = []; sessionCursor = sessionThrough = null; sessionHasMore = false;
  sessionLoading = true; sessionMoreLoading = false; sessionError = false;
  renderSessions();
  searchTimer = setTimeout(resetSessions,200);
});
$('load-more-sessions').addEventListener('click',loadMoreSessions);
$('session-list').addEventListener('scroll',() => {
  const pane = $('session-list');
  const pager = $('load-more-sessions'), bounds = pager.getBoundingClientRect(), area = pane.getBoundingClientRect();
  if (pane.scrollTop > 0 && !pager.hidden && bounds.top < area.bottom + 120 && bounds.bottom >= area.top && !sessionError) loadMoreSessions();
});
$('device-filter').addEventListener('change',e => setDeviceFilter(e.target.value));
document.querySelectorAll('[data-organization]').forEach(button => button.addEventListener('click',() => setSessionOrganization(button.dataset.organization)));
$('session-items').addEventListener('click',event => {
  const button = event.target.closest('[data-directory]');
  if (button) openSessionDirectory(button.dataset.directory);
});
$('new-agent').addEventListener('click',newSession); $('empty-new-agent').addEventListener('click',newSession);
$('devices-button').addEventListener('click',() => { toggleSidebar(false); $('devices-dialog').showModal(); });
$('files-button').addEventListener('click',() => { $('file-device').value = currentDevice(); toggleSidebar(false); $('files-dialog').showModal(); });
$('agent-device').addEventListener('change',() => { suggestDirectory(); renderNewSessionModel(); });
$('agent-kind').addEventListener('change',renderNewSessionModel);
$('browse-agent-directory').addEventListener('click',() => browseDirectory($('agent-cwd').value.trim() || state.devices.find(d => d.id === $('agent-device').value)?.capabilities.home || '/'));
$('recent-directory-items').addEventListener('click',event => {
  const button = event.target.closest('[data-recent-directory]');
  if (button) { cancelDirectoryBrowse(); $('directory-browser').hidden = true; $('agent-cwd').value = button.dataset.recentDirectory; }
});
$('directory-entries').addEventListener('click',event => { const button = event.target.closest('[data-directory-path]'); if (button) browseDirectory(button.dataset.directoryPath); });
$('directory-parent').addEventListener('click',() => { if (directoryListing) browseDirectory(directoryListing.parent); });
$('directory-home').addEventListener('click',() => browseDirectory(state.devices.find(d => d.id === $('agent-device').value)?.capabilities.home || '/'));
$('directory-more').addEventListener('click',() => { if (directoryListing) browseDirectory(directoryListing.path,true); });
$('choose-directory').addEventListener('click',() => { if (directoryListing) { $('agent-cwd').value = directoryListing.path; cancelDirectoryBrowse(); $('directory-browser').hidden = true; } });
$('close-directory-browser').addEventListener('click',() => { cancelDirectoryBrowse(); $('directory-browser').hidden = true; });
$('agent-dialog').addEventListener('close',() => { recentDirectoryRequest++; cancelDirectoryBrowse(); });
$('agent-form').addEventListener('submit',e => {
  e.preventDefault();
  submit(e.currentTarget,async () => {
    const cwd = $('agent-cwd').value.trim(), kind = $('agent-kind').value;
    const name = `${kind} · ${cwd.replace(/\/$/,'').split('/').pop().slice(0,35)} · ${Date.now().toString(36)}`;
    const agent = await api('agents',{device:$('agent-device').value,kind,name,cwd,model:$('agent-model').value});
    const device = state.devices.find(d => d.id === agent.device_id);
    const created = {...agent,device_name:device.name,last_activity:agent.created_at};
    sessionRevision++; refreshRequest++; refreshing = false;
    stateStream?.close();
    state.agents = [created,...state.agents.filter(item=>item.id!==created.id)];
    $('agent-dialog').close();
    if (deviceFilter && deviceFilter !== agent.device_id) {
      deviceFilter = agent.device_id; sessionStorage.setItem('relay-device-filter',deviceFilter);
    }
    sessionOrganization = 'directory'; sessionStorage.setItem('relay-session-organization','directory');
    sessionMoreLoading = sessionLoading = sessionError = false; sessionHasMore = false;
    clearTimeout(searchTimer); $('search').value = '';
    activeDirectory = directoryKey(created); directoryExpanded = true; sessionThrough = sessionCursor = null;
    const previousDirectory = state.directories?.find(entry=>directoryKey(entry)===activeDirectory);
    const directory = {device_id:created.device_id,cwd:created.cwd,session_count:Number(previousDirectory?.session_count || 0)+1,last_activity:created.last_activity};
    state.directories = [directory,...(state.directories || []).filter(entry=>directoryKey(entry)!==activeDirectory)];
    state.active_directory = directory;
    sessionRows = [created];
    sessionStorage.setItem('relay-active-directory',activeDirectory);
    renderDeviceFilter(); selectAgent(agent.id); $('prompt').focus(); await refresh();
  });
});
$('prompt').addEventListener('input',() => {
  if (selected) { drafts.set(selected,$('prompt').value); sessionStorage.setItem('relay-draft:' + selected,$('prompt').value); }
  renderHeader();
});
$('prompt').addEventListener('keydown',e => {
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) {
    e.preventDefault(); if (!$('send-button').disabled) $('send-form').requestSubmit();
  }
});
$('send-form').addEventListener('submit',async e => {
  e.preventDefault();
  const text = $('prompt').value.trim(), id = selected, attachments = [...(attachmentDrafts.get(selected)||[])];
  if (window.RelayVoice?.active() || (!text && !attachments.length) || uploadingAttachments || !id || sending || sessionSettingsSaving.has(id) || $('prompt').disabled) return;
  sending = true; renderHeader();
  try {
    await api('jobs',{kind:'prompt',agent:id,prompt:text,images:attachments.filter(isImageAttachment).map(item=>item.id),files:attachments.filter(item=>!isImageAttachment(item)).map(item=>item.id),permission_mode:$('permission-mode').hidden ? 'device' : $('permission-mode').value,model:$('session-model').value});
    attachmentDrafts.set(id,(attachmentDrafts.get(id)||[]).filter(img=>!attachments.some(sent=>sent.id===img.id)));
    if (selected === id && $('prompt').value.trim() === text) { $('prompt').value = ''; drafts.delete(id); sessionStorage.removeItem('relay-draft:' + id); }
    if (selected === id) { await loadConversation(); scrollBottom(); if (!matchMedia('(pointer: coarse)').matches) $('prompt').focus(); }
    refresh();
  } catch(error) { toast(error.message); }
  finally { sending = false; renderHeader(); }
});
$('stop-generation').addEventListener('click',async () => {
  try { for (const job of activeJobs.filter(j => j.status === 'running')) await api('jobs/' + job.id + '/cancel',{}); await loadConversation(); }
  catch(error) { toast(error.message); }
});
$('load-older').addEventListener('click',async () => {
  const oldest = [...messages.values()].sort((a,b) => a.created_at - b.created_at || (a.id < b.id ? -1 : 1))[0];
  const before = oldest.created_at + '|' + oldest.id;
  loadingOlder = true; $('load-older').disabled = true;
  try { await loadConversation(before); } catch(error) { toast(error.message); }
  finally { loadingOlder = false; $('load-older').disabled = false; }
});
$('new-messages').addEventListener('click',scrollBottom);
$('message-scroll').addEventListener('scroll',() => {
  const pane = $('message-scroll'); if (pane.scrollHeight - pane.scrollTop - pane.clientHeight < 80) $('new-messages').hidden = true;
});
$('file-form').addEventListener('submit',e => {
  e.preventDefault();
  submit(e.currentTarget,async () => {
    await api('jobs',{kind:'file_read',device:$('file-device').value,path:$('file-path').value});
    $('file-path').value = ''; await refresh();
  });
});
$('open-sidebar').addEventListener('click',() => toggleSidebar(true));
$('close-sidebar').addEventListener('click',() => toggleSidebar(false));
$('sidebar-backdrop').addEventListener('click',() => toggleSidebar(false));
document.addEventListener('click',async e => {
  const target = e.target.closest('[data-share-file],[data-view-image],[data-remove-image],[data-agent],[data-view-device],[data-close],[data-cancel],[data-download],[data-copy-code]');
  if (!target) return;
  try {
    if (target.dataset.shareFile) openFileShare(target.dataset.shareFile,target.dataset.shareName);
    if (target.dataset.viewImage) {
      e.preventDefault();
      const img=document.createElement('img'); img.dataset.imageId=target.dataset.viewImage;
      img.alt=target.querySelector('img').alt;img.crossOrigin='anonymous';img.referrerPolicy='no-referrer';
      $('share-image').dataset.file=target.dataset.viewImage;$('image-title').textContent=img.alt;$('image-view').replaceChildren(img);
      $('image-dialog').showModal();loadImages($('image-view'));
    }
    if (target.dataset.removeImage) {attachmentDrafts.set(selected,(attachmentDrafts.get(selected)||[]).filter(img=>img.id!==target.dataset.removeImage));renderHeader();}
    if (target.dataset.agent) selectAgent(target.dataset.agent);
    if (target.dataset.viewDevice) {
      setDeviceFilter(target.dataset.viewDevice); $('devices-dialog').close();
      if (matchMedia('(max-width: 760px)').matches) toggleSidebar(true);
    }
    if (target.dataset.close) $(target.dataset.close).close();
    if (target.dataset.cancel) { await api('jobs/' + target.dataset.cancel + '/cancel',{}); await refresh(); }
    if (target.dataset.download) await downloadFile(target.dataset.download);
    if (target.hasAttribute('data-copy-code')) { await navigator.clipboard.writeText(target.closest('.code-block').querySelector('pre').textContent); toast('已复制'); }
  } catch(error) { toast(error.message); }
});
document.addEventListener('keydown',e => { if (e.key === 'Escape') toggleSidebar(false); });
document.addEventListener('visibilitychange',() => {
  if (document.hidden) { conversationStream?.pause(); stateStream?.pause(); }
  else { conversationStream?.resume(); ensureStateStream(); }
});
window.addEventListener('pagehide',() => { saveConversationView();conversationStream?.pause();stateStream?.pause();window.RelayViewCache.flush(); });
$('message-scroll').addEventListener('scroll',scheduleConversationSave,{passive:true});
window.addEventListener('pageshow',() => { if (!document.hidden) { conversationStream?.resume(); ensureStateStream(); } });
$('connect-code').textContent = `请阅读 ${window.RelayPublicConfig?.server || location.origin}/install-agent.md，帮我安装并连接 Relay CLI 和 agent-bridge skill，设置后台自启并同步整机会话，令牌优先复用本机已有配置，没有则提示我在终端隐藏输入。`;
if (selected) $('prompt').value = sessionStorage.getItem('relay-draft:' + selected) || '';
// Detect local subscription changes (selection, pagination, preview) without polling state.
setInterval(ensureStateStream,1000);

const isImageAttachment = item => item.id.startsWith('img_');
function renderAttachments() {
  const attachments = attachmentDrafts.get(selected) || [];
  const signature = JSON.stringify(attachments);
  const list = $('attachment-list'); list.hidden = attachments.length === 0;
  if (list.dataset.signature === signature) return;
  list.dataset.signature = signature;
  list.innerHTML = attachments.map(item=>`<div class="attachment${isImageAttachment(item)?'':' file-attachment'}" title="${esc(item.name)}">${isImageAttachment(item)?`<img data-image-id="${esc(item.id)}" alt="${esc(item.name)}" crossorigin="anonymous" referrerpolicy="no-referrer">`:`<span class="attachment-name">${esc(item.name)}</span><small>${size(item.size)}</small>`}<button type="button" data-remove-image="${esc(item.id)}" aria-label="移除 ${esc(item.name)}">×</button></div>`).join('');
  loadImages(list);
}

function loadImages(container) {
  for (const img of container.querySelectorAll('img[data-image-id]:not([data-loading])')) {
    img.dataset.loading = 'true';
    loadImage(img);
  }
}
$('image-dialog').addEventListener('close',()=>$('image-view').replaceChildren());

async function loadImage(img,retried=false) {
  const id=img.dataset.imageId, account=generation;
  try {
    let entry=imageUrls.get(id);
    if (!entry || entry.expiresAt < Date.now()+30000) {
      if (!entry?.pending) {
        const pending=api(`images/${encodeURIComponent(id)}/url`);
        entry={pending,expiresAt:0}; imageUrls.set(id,entry);
      }
      const grant=await entry.pending;
      if (account!==generation) return;
      imageUrls.set(id,grant); entry=grant;
    }
    if (account!==generation || !img.isConnected) return;
    img.onerror=()=>{
      // Lazy loading can begin after a signature has expired. Refresh it once.
      if (!retried && account===generation && img.isConnected) {imageUrls.delete(id);loadImage(img,true);}
      else img.title='图片暂时无法加载，请刷新页面重试';
    };
    img.src=entry.url;
  } catch(error) {
    if(account===generation) {imageUrls.delete(id);img.title='图片暂时无法加载，请刷新页面重试';}
  }
}
async function addAttachments(files) {
  const id=selected, account=generation;
  if (!id || $('attach-image').disabled) return;
  const list=[...files], device=state.devices.find(d=>d.id===state.agents.find(a=>a.id===id)?.device_id);
  if (!list.length) return;
  if ((attachmentDrafts.get(id)?.length||0)+list.length>8) {toast('每条消息最多 8 个附件，其中图片最多 4 张');return;}
  if (!device?.capabilities.file_input && list.some(file=>!RelayImages.isImage(file))) {toast('发送文件需要将目标设备 Relay 升级至 0.6.9 并重启后台进程');return;}
  uploadingAttachments++; renderHeader();
  const controller=new AbortController();attachmentUploads.add(controller);
  const updateProgress=(name,stage,progress)=>{
    if(account!==generation)return;
    attachmentUploadProgress={id,name,stage,progress};renderUploadProgress();
  };
  try {
    for (const file of list) {
      updateProgress(file.name,'校验中',0);
      let image=RelayImages.isImage(file),prepared;
      if (image) {
        try {prepared=await RelayImages.prepare(file,controller.signal);}
        catch(error) {
          if (error.name==='AbortError' || !device?.capabilities.file_input) throw error;
          // Unsupported raster formats can still be sent as original files.
          image=false;
        }
      }
      if (!image) {
        const limit=device?.capabilities.max_attachment_bytes || 16*1024*1024;
        if(file.size>RelayImages.maxFileBytes)throw new Error('单个文件最大 1 GiB');
        if(file.size>limit)throw new Error('发送大附件需要目标设备 Relay CLI 0.7.9+，请升级并重启守护进程');
        if((attachmentDrafts.get(id)||[]).reduce((sum,item)=>sum+item.size,0)+file.size>RelayImages.maxTotalBytes)throw new Error('每条消息的附件合计最大 2 GiB');
        prepared=await RelayImages.prepareFile(file,controller.signal,p=>updateProgress(file.name,'校验中',p));
      }
      if(account!==generation) return;
      const current=attachmentDrafts.get(id)||[],images=current.filter(isImageAttachment);
      if(image && images.length>=4)throw new Error('每条消息最多 4 张图片');
      if(image && images.reduce((sum,item)=>sum+item.size,0)+prepared.size>12*1024*1024)throw new Error('每条消息的图片合计最大 12 MiB');
      const totalLimit=device?.capabilities.max_attachment_bytes>16*1024*1024?RelayImages.maxTotalBytes:32*1024*1024;
      if(current.reduce((sum,item)=>sum+item.size,0)+prepared.size>totalLimit)throw new Error('附件总量超限：新版设备每条最大 2 GiB，旧版设备最大 32 MiB，请升级目标设备');
      updateProgress(file.name,'上传中',0);
      const attachment=await RelayImages.upload(prepared,async(path,body)=>{
        if(account!==generation)throw new DOMException('账号已退出','AbortError');
        return api(path,body);
      },controller.signal,image?'images':'attachments',p=>updateProgress(file.name,'上传中',p));
      if(account!==generation) return;
      attachmentDrafts.set(id,[...current,attachment]);renderAttachments();
    }
  } catch(error) {if(account===generation)toast(error.name==='AbortError'?'附件上传已取消或超时，请重试':error.message);}
  finally {attachmentUploads.delete(controller);uploadingAttachments--;if(account===generation)attachmentUploadProgress=null;renderHeader();}
}
function renderUploadProgress() {
  const row=$('attachment-upload-status'),progress=attachmentUploadProgress;
  row.hidden=!progress||progress.id!==selected;
  if(row.hidden)return;
  $('attachment-upload-label').textContent=`${progress.name} · ${progress.stage} ${Math.round(progress.progress*100)}%`;
  $('attachment-upload-meter').value=progress.progress;
}
$('cancel-attachment-upload').addEventListener('click',()=>{for(const controller of attachmentUploads)controller.abort();});
let attachmentViewportHeight=null;
$('image-input').addEventListener('click',event=>{
  if($('image-input').disabled||!signedIn||!selected){event.preventDefault();return;}
  if(!matchMedia('(max-width: 760px)').matches)return;
  const viewport=window.visualViewport,layoutHeight=Math.max(document.documentElement.clientHeight,innerHeight);
  // Let the real input's default action open the picker within this trusted tap.
  // Use the keyboard-free layout before Safari reads its popover anchor rect.
  attachmentViewportHeight=viewport&&Math.abs(viewport.scale-1)<0.05&&viewport.height<layoutHeight-80?layoutHeight:null;
  $('prompt').blur();updateViewport();
});
function finishAttachmentPicker(){attachmentViewportHeight=null;requestAnimationFrame(updateViewport);}
$('image-input').addEventListener('change',()=>{finishAttachmentPicker();addAttachments($('image-input').files);$('image-input').value='';});
$('image-input').addEventListener('cancel',finishAttachmentPicker);
$('prompt').addEventListener('paste',e=>{const files=[...(e.clipboardData?.files||[])];if(files.length){e.preventDefault();addAttachments(files);}});
$('send-form').addEventListener('dragover',e=>{if(e.dataTransfer?.types.includes('Files'))e.preventDefault();});
$('send-form').addEventListener('drop',e=>{if(e.dataTransfer?.files.length){e.preventDefault();addAttachments(e.dataTransfer.files);}});

function updateViewport() {
  if(!matchMedia('(max-width: 760px)').matches) return;
  const viewport=window.visualViewport;
  // Ignore pinch zoom; preserve the user's zoom gesture and accessibility controls.
  if(viewport && Math.abs(viewport.scale-1)>0.05) return;
  document.documentElement.style.setProperty('--viewport-height',(attachmentViewportHeight??viewport?.height??innerHeight)+'px');
  document.documentElement.style.setProperty('--viewport-top',(attachmentViewportHeight!==null?0:viewport?.offsetTop||0)+'px');
}
window.visualViewport?.addEventListener('resize',updateViewport);
window.visualViewport?.addEventListener('scroll',updateViewport);
window.addEventListener('resize',updateViewport);
window.addEventListener('resize',resizePrompt);
window.addEventListener('focus',()=>requestAnimationFrame(updateViewport));
document.addEventListener('focusin',event=>{
  if(event.target!==$('image-input'))attachmentViewportHeight=null;
  requestAnimationFrame(updateViewport);
});
updateViewport();

let shareTarget=null,shareRequest=0,sharePicker=null,shareSubmitting=false;
function sharePath(target) {return target.type==='file'?'file-shares':`agents/${encodeURIComponent(target.id)}/shares`;}
function openFileShare(id,name) {openShare({type:'file',id,name});}
function openShare(target) {
  shareTarget=target;$('share-title').textContent=target.type==='file'?'分享文件':'分享会话';
  sharePicker={items:new Map(),chosen:new Set(),before:null,more:true,loading:false,loaded:false};shareSubmitting=false;
  $('share-dialog').classList.toggle('conversation-share',target.type==='conversation');
  $('share-scope').hidden=target.type==='file';$('share-scope').querySelector('[value="all"]').checked=true;
  $('share-picker').hidden=true;$('share-messages').replaceChildren();$('share-picker-status').textContent='';
  clearShareResult();updateShareSelection();
  $('share-description').textContent=target.type==='file'?`分享「${target.name||'文件'}」的当前版本，持有链接的人无需登录即可预览或下载。之后的文件变化不会加入分享。`:'分享整个会话或选中的消息。持有链接的人无需登录即可查看，后续新消息不会加入分享。';
  $('share-list').textContent='正在加载…';$('share-dialog').showModal();
  loadShares().catch(error=>{if($('share-dialog').open)$('share-list').textContent=error.message;});
}
function clearShareResult() {$('share-link').value='';$('share-result').hidden=true;delete $('share-result').dataset.id;}
function selectingShareMessages() {return shareTarget?.type==='conversation'&&$('share-scope').querySelector('[value="selected"]').checked;}
function updateShareSelection() {
  const picker=sharePicker,count=picker?.chosen.size||0;
  $('share-selected-count').textContent=`已选 ${count} 条`;
  $('share-create').disabled=shareSubmitting||(selectingShareMessages()&&!count);
  $('share-scope').disabled=shareSubmitting;
  $('share-select-loaded').disabled=shareSubmitting||!picker?.items.size;
  $('share-clear-selection').disabled=shareSubmitting||!count;
  $('share-load-older').disabled=shareSubmitting||!!picker?.loading;
  $('share-messages').querySelectorAll('input').forEach(input=>{input.disabled=shareSubmitting;});
}
function shareMessageKey(message) {const s=message.selection;return JSON.stringify([s.id,s.start,s.end]);}
function renderShareMessages() {
  const picker=sharePicker;
  const items=[...picker.items.entries()].sort((a,b)=>a[1].created_at-b[1].created_at||a[1].selection.id.localeCompare(b[1].selection.id)||a[1].selection.start-b[1].selection.start);
  $('share-messages').innerHTML=items.map(([key,m])=>{
    const who=m.role==='user'?'你':kindName(state.agents.find(a=>a.id===shareTarget.id)?.kind);
    const attachments=[...(m.images||[]),...(m.files||[])].map(f=>f.name).join('、');
    return `<div class="share-choice"><label><input type="checkbox" data-share-message="${esc(key)}" ${picker.chosen.has(key)?'checked':''} aria-label="选择${esc(who)}的消息：${esc(m.content.slice(0,50)||attachments)}"><span class="share-choice-body"><span class="share-choice-meta"><span>${esc(who)}</span><time>${date(m.created_at)}</time></span><span class="share-choice-excerpt">${esc(m.content.slice(0,240))}</span>${attachments?`<span class="share-choice-files">附件：${esc(attachments)}</span>`:''}</span></label>${m.content.length>160||m.content.split('\n').length>3?`<details><summary>展开全文</summary><pre>${esc(m.content)}</pre></details>`:''}</div>`;
  }).join('');
  $('share-load-older').hidden=!picker.more;updateShareSelection();
}
async function loadShareMessages() {
  const picker=sharePicker,target=shareTarget,account=generation;
  if(!picker||picker.loading||!picker.more||target?.type!=='conversation')return;
  picker.loading=true;$('share-picker-status').textContent='正在加载消息…';$('share-messages').setAttribute('aria-busy','true');updateShareSelection();
  try {
    const reply=await api(`agents/${encodeURIComponent(target.id)}/share-preview${picker.before?'?before='+encodeURIComponent(picker.before):''}`);
    if(picker!==sharePicker||target!==shareTarget||account!==generation)return;
    const list=$('share-messages'),oldHeight=list.scrollHeight,oldTop=list.scrollTop,first=!picker.loaded;
    for(const m of reply.messages){const key=shareMessageKey(m);if(!picker.items.has(key))picker.items.set(key,m);}
    picker.before=reply.next_before;picker.more=reply.has_more;picker.loaded=true;
    renderShareMessages();list.scrollTop=first?list.scrollHeight:oldTop+list.scrollHeight-oldHeight;
    $('share-picker-status').textContent=picker.items.size?'':'没有可分享的消息。';
  } catch(error) {
    if(picker===sharePicker&&account===generation){$('share-picker-status').textContent=error.message;$('share-load-older').hidden=false;$('share-load-older').textContent='重试加载';}
  } finally {
    if(picker===sharePicker){picker.loading=false;$('share-messages').setAttribute('aria-busy','false');updateShareSelection();}
  }
}
$('share-scope').addEventListener('change',()=>{
  $('share-picker').hidden=!selectingShareMessages();clearShareResult();updateShareSelection();
  if(selectingShareMessages()&&!sharePicker.loaded)loadShareMessages();
});
$('share-messages').addEventListener('change',event=>{
  const input=event.target.closest('[data-share-message]');if(!input||!sharePicker)return;
  if(input.checked)sharePicker.chosen.add(input.dataset.shareMessage);else sharePicker.chosen.delete(input.dataset.shareMessage);
  clearShareResult();updateShareSelection();
});
$('share-select-loaded').addEventListener('click',()=>{for(const key of sharePicker.items.keys())sharePicker.chosen.add(key);clearShareResult();renderShareMessages();});
$('share-clear-selection').addEventListener('click',()=>{sharePicker.chosen.clear();clearShareResult();renderShareMessages();});
$('share-load-older').addEventListener('click',()=>{$('share-load-older').textContent='加载更早消息';loadShareMessages();});
async function loadShares() {
  const target=shareTarget,request=++shareRequest,account=generation;if(!target)return;
  const result=await api(sharePath(target)+(target.type==='file'?'?file='+encodeURIComponent(target.id):''));
  if(target!==shareTarget||request!==shareRequest||account!==generation)return;
  const active=result.shares.filter(share=>!share.revoked_at&&share.expires_at*1000>Date.now());
  $('share-list').innerHTML=active.length?active.map(share=>`<div class="share-entry"><span>${date(share.created_at)} 创建<br><small>${date(share.expires_at)} 到期</small></span><button type="button" class="button secondary" data-revoke-share="${esc(share.id)}">撤销</button></div>`).join(''):'<p class="account-help">没有有效的分享链接。</p>';
}
$('share-conversation').addEventListener('click',()=>openShare({type:'conversation',id:selected}));
$('share-image').addEventListener('click',()=>openFileShare($('share-image').dataset.file,$('image-title').textContent));
$('share-form').addEventListener('submit',async event=>{
  event.preventDefault();const target=shareTarget,account=generation;
  if(!target||shareSubmitting||selectingShareMessages()&&!sharePicker.chosen.size)return;
  const chosen=selectingShareMessages()?{messages:[...sharePicker.chosen].map(key=>sharePicker.items.get(key).selection)}:{};
  shareSubmitting=true;updateShareSelection();
  try {
    const share=await api(sharePath(target),{expiresIn:Number($('share-duration').value),...(target.type==='file'?{file:target.id}:chosen)});
    if(account!==generation||target!==shareTarget||!$('share-dialog').open)return;
    $('share-link').value=location.origin+share.path;$('share-result').dataset.id=share.id;$('share-result').hidden=false;
    $('share-result-note').textContent=`${date(share.expires_at)} 到期 · ${share.file?size(share.file.size):share.message_count+' 条消息'}`;
    $('share-result').scrollIntoView({block:'nearest'});
    await loadShares();
  } catch(error){if(account===generation)toast(error.message);}
  finally{if(target===shareTarget){shareSubmitting=false;updateShareSelection();}}
});
$('copy-share').addEventListener('click',async()=>{
  try{await navigator.clipboard.writeText($('share-link').value);toast('分享链接已复制');}
  catch{$('share-link').focus();$('share-link').select();toast('请复制选中的链接');}
});
$('share-list').addEventListener('click',async event=>{
  const button=event.target.closest('[data-revoke-share]');if(!button)return;
  button.disabled=true;
  try{await api(`shares/${encodeURIComponent(button.dataset.revokeShare)}/revoke`,{});if($('share-result').dataset.id===button.dataset.revokeShare){$('share-link').value='';$('share-result').hidden=true;}await loadShares();toast('分享已撤销');}
  catch(error){toast(error.message);button.disabled=false;}
});
$('share-dialog').addEventListener('close',()=>{shareTarget=null;sharePicker=null;shareSubmitting=false;shareRequest++;clearShareResult();$('share-messages').replaceChildren();$('share-list').replaceChildren();});
