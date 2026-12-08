'use strict';

// Paths always refer to the source device, never the browser's filesystem.
function localFileLink(href, context = {}) {
  if (typeof href !== 'string' || !href || /[\u0000-\u001f\u007f]/.test(href)) return null;
  let value = href, fragment = '', alreadyDecoded = false;
  const hash = value.indexOf('#');
  if (hash >= 0) { fragment = value.slice(hash + 1); value = value.slice(0,hash); }
  // A relative file:line is a source reference, rather than a URI scheme.
  const sourceLine=/^([^/:]+\.[^/:]+):(\d+)(?::\d+)?$/.exec(value);
  if (sourceLine) value=sourceLine[1];
  if (!value) {
    if (!context.path) return null;
    value = context.path; alreadyDecoded = true;
  } else if (/^file:/i.test(value)) {
    // A file URI with a remote host is not a path on this device.
    const uri = /^file:(?:\/\/(?:localhost)?(?=\/))?(\/[^?]*)(?:\?.*)?$/i.exec(value);
    if (!uri) return null;
    value = uri[1];
  } else {
    if (/^[a-z][a-z\d+.-]*:/i.test(value) || value.startsWith('//')) return null;
    value = value.split('?')[0];
  }
  try { if (!alreadyDecoded) value = decodeURIComponent(value); fragment = decodeURIComponent(fragment); }
  catch { return null; }
  if (!value || /[\u0000-\u001f\u007f\\]/.test(value) || /^[a-z][a-z\d+.-]*:/i.test(value) || value.startsWith('//')) return null;
  const suffix = /:(\d+)(?::\d+)?$/.exec(value);
  let line = suffix ? Number(suffix[1]) : sourceLine ? Number(sourceLine[2]) : 0;
  if (suffix) value = value.slice(0,suffix.index);
  const lines = /^L?(\d+)(?:C\d+)?(?:-L?\d+(?:C\d+)?)?$/i.exec(fragment);
  if (lines) line = Number(lines[1]);
  const directory = value.endsWith('/') || value === '.' || value === '..';
  if (!value.startsWith('/') && !value.startsWith('~/')) {
    if (!context.base) return context.deviceId ? null : {path:value};
    value = context.base.replace(/\/$/,'') + '/' + value;
  }
  // Normalize dot segments without interpreting percent escapes a second time.
  const home = value.startsWith('~/'), parts = [];
  for (const part of value.slice(home ? 2 : 1).split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') {
      // Let the device expand ~ before resolving parent directories.
      if (home && (!parts.length || parts.at(-1) === '..')) parts.push(part);
      else parts.pop();
    } else parts.push(part);
  }
  return {deviceId:context.deviceId,path:(home ? '~/' : '/') + parts.join('/'),line,fragment:lines ? '' : fragment,...(directory ? {kind:'directory'} : {})};
}

async function readArtifact(id, expected) {
  const grant = await api('files/' + encodeURIComponent(id) + '/url');
  const response = grant.storage === 'oss' ? await fetch(grant.url,{credentials:'omit',referrerPolicy:'no-referrer'}) : await api('files/' + encodeURIComponent(id),undefined,true);
  if (!response.ok) throw new Error('缓存文件暂不可用，请重试');
  const data = await response.arrayBuffer(), sha = grant.sha256;
  if (data.byteLength > 16 * 1024 * 1024) throw new Error('文件超过 16 MiB 限制');
  if (!crypto.subtle) throw new Error('浏览器文件校验需要 HTTPS 或 localhost，也可使用 CLI 下载');
  const hash = [...new Uint8Array(await crypto.subtle.digest('SHA-256',data))].map(x => x.toString(16).padStart(2,'0')).join('');
  if (hash !== sha || (expected && (hash !== expected.sha256 || data.byteLength !== expected.size))) throw new Error('文件校验失败，请重新取回');
  const encodedName = /filename\*=UTF-8''([^;]+)/i.exec(response.headers.get('Content-Disposition') || '');
  const name = expected?.name || grant.name || (encodedName ? decodeURIComponent(encodedName[1]) : 'download');
  return {id,name,data,sha256:hash};
}

function saveArtifact(file) {
  const url = URL.createObjectURL(new Blob([file.data],{type:'application/octet-stream'}));
  const anchor = document.createElement('a'); anchor.href = url; anchor.download = file.name;
  document.body.append(anchor); anchor.click(); anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url),1000);
}

let filePreview = null;
let previewHistory = [], navigatingPreview = false;
const directoryPreviewCache = new Map(), messageFileReferences = new Map();
function showFilePreviewCheck(preview, status = '已校验') {
  if (!previewCurrent(preview) || !preview.file || preview.nativeId) return;
  const checkedAt = preview.entry?.checkedAt;
  const timestamp = Number.isFinite(checkedAt) && checkedAt > 0 ? new Date(checkedAt) : null;
  const sameDay = timestamp?.toDateString() === new Date().toDateString();
  const checked = timestamp ? timestamp.toLocaleString('zh-CN',{
    ...(sameDay ? {} : {month:'2-digit',day:'2-digit'}),hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false,
  }) : '';
  if (!state.devices.find(d => d.id === preview.deviceId)?.online) status = '设备离线，显示缓存';
  $('file-preview-info').textContent = size(preview.file.data.byteLength) + ' · ' + status + (checked ? ' · 校验于 ' + checked : '');
  $('file-preview-info').title = (timestamp ? '最近校验：' + timestamp.toLocaleString('zh-CN') + '\n' : '') + '取回时间：' + new Date(preview.entry.fetchedAt).toLocaleString('zh-CN');
}
function showPreviewFile(preview, entry, cached = false) {
  if (!previewCurrent(preview)) return;
  preview.entry = entry; preview.file = entry.file;
  $('file-preview-name').textContent = entry.file.name;
  showFilePreviewCheck(preview,cached ? '已缓存' : '已校验');
  $('download-file-preview').disabled = false;
  $('share-file-preview').disabled = false;
  $('open-file-preview').href = '/file#' + encodeURIComponent(entry.file.id);
  $('open-file-preview').hidden = false;
  renderFilePreview(preview);
}

function closeFilePreview(restoreFocus = true, keepHistory = false) {
  const previous = filePreview; filePreview = null;
  if (!keepHistory) previewHistory = [];
  if (!signedIn) { directoryPreviewCache.clear(); messageFileReferences.clear(); }
  stopFilePreviewWatch(previous);
  if (previous?.url) URL.revokeObjectURL(previous.url);
  if (previous?.wake) previous.wake();
  clearTimeout(previous?.checkTimer);
  if (previous?.job && !terminal.has(previous.job.status)) api('jobs/' + previous.job.id + '/cancel',{}).catch(()=>{});
  $('file-preview').hidden = true;
  $('file-preview-content').replaceChildren();
  $('file-preview-name').textContent = '文件预览';
  $('file-preview-source').textContent = '';
  $('file-preview-info').textContent = '';
  $('file-preview-info').title = '';
  $('download-file-preview').disabled = true;
  $('share-file-preview').disabled = true;
  $('open-file-preview').hidden = true;
  $('open-file-preview').removeAttribute('href');
  setPreviewFullscreen(false);
  updatePreviewLayout();
  if (restoreFocus && previous?.trigger?.isConnected) previous.trigger.focus({preventScroll:true});
}

function previewCurrent(preview) { return filePreview === preview && generation === preview.account && signedIn; }

async function openFilePreview(link, trigger) {
  if (!signedIn || !link.deviceId || !state.devices.some(d => d.id === link.deviceId)) return;
  if (link.kind === 'directory') return openDirectoryPreview(link,trigger);
  if (filePreview?.deviceId === link.deviceId && filePreview.path === link.path) {
    Object.assign(filePreview,{line:link.line,fragment:link.fragment});
    if (filePreview.file) renderFilePreview(filePreview);
    return;
  }
  const preview = beginFilePreview({...link,mode:'file'},trigger);
  const cached = await cachedPreviewFile(preview).catch(() => null);
  if (!previewCurrent(preview)) return;
  // The installed Mac wrapper identifies directories as non-regular files.
  // Browse that path without changing its direct-file reader or caching route.
  if (preview.nativeError?.includes('只能预览普通文件')) {
    delete preview.nativeError; preview.mode='directory'; updatePreviewNavigation(preview);
    return fetchDirectoryPreview(preview);
  }
  if (cached) showPreviewFile(preview,cached,true);
  if (cached && supportsFilePreviewWatch(preview)) { await renewFilePreviewWatch(preview); scheduleFilePreviewCheck(preview); }
  else if (!cached || Date.now() - cached.checkedAt >= filePreviewCheckInterval(preview)) await fetchFilePreview(preview);
  else scheduleFilePreviewCheck(preview);
}

function updatePreviewLayout() {
  const covered = !!filePreview && ($('file-preview').classList.contains('fullscreen') || matchMedia('(max-width: 760px)').matches);
  document.querySelector('.conversation').inert = covered;
  $('sidebar').inert = covered;
  $('file-preview').setAttribute('role',covered ? 'dialog' : 'complementary');
  if (covered) $('file-preview').setAttribute('aria-modal','true');
  else $('file-preview').removeAttribute('aria-modal');
}
function setPreviewFullscreen(enabled) {
  $('file-preview').classList.toggle('fullscreen',enabled);
  const button = $('fullscreen-file-preview'), label = enabled ? '退出全屏' : '全屏预览';
  button.setAttribute('aria-label',label); button.title = label;
  button.setAttribute('aria-pressed',String(enabled));
  button.innerHTML = icon(enabled ? 'collapse' : 'expand');
  updatePreviewLayout();
}
matchMedia('(max-width: 760px)').addEventListener('change',updatePreviewLayout);

async function fetchFilePreview(preview) {
  if (preview.mode === 'directory') return fetchDirectoryPreview(preview);
  if (!previewCurrent(preview) || preview.loading) return;
  if (preview.file && !state.devices.find(d => d.id === preview.deviceId)?.online) {
    $('file-preview-info').textContent = '设备离线，显示缓存';
    scheduleFilePreviewCheck(preview); return;
  }
  preview.loading = true;
  clearTimeout(preview.checkTimer);
  $('retry-file-preview').hidden = true;
  if (!preview.file) $('file-preview-content').replaceChildren();
  try {
    $('file-preview-info').textContent = '正在请求文件…';
    const request = {kind:'file_read',device:preview.deviceId,path:preview.path,browse:true};
    if (preview.file) request.cached_artifact = preview.file.id;
    let job;
    try { job = await api('jobs',request); }
    catch(error) {
      if (error.status !== 404 || !preview.file || !previewCurrent(preview)) throw error;
      delete request.cached_artifact; job = await api('jobs',request);
    }
    preview.job = job;
    if (!previewCurrent(preview)) {
      if (!terminal.has(job.status)) api('jobs/' + job.id + '/cancel',{}).catch(()=>{});
      return;
    }
    while (!terminal.has(preview.job.status)) {
      const online = state.devices.find(d => d.id === preview.deviceId)?.online;
      $('file-preview-info').textContent = preview.file ? '已缓存 · 正在检查更新…' : preview.job.status === 'queued' ? (online ? '等待设备取回…' : '设备离线，等待上线后取回…') : '正在取回文件…';
      await new Promise(resolve => {
        const timer = setTimeout(resolve,500);
        preview.wake = () => { clearTimeout(timer); resolve(); };
      });
      preview.wake = null;
      if (!previewCurrent(preview)) return;
      preview.job = await api('jobs/' + job.id);
      if (!previewCurrent(preview)) return;
    }
    if (preview.job.status !== 'succeeded') throw new Error(preview.job.error || (preview.job.status === 'cancelled' ? '取回已取消' : '无法取回文件'));
    if (!preview.job.artifact_id && preview.job.output) {
      const listing=JSON.parse(preview.job.output);
      if (Array.isArray(listing.entries)) {
        stopFilePreviewWatch(preview);
        if (preview.url) { URL.revokeObjectURL(preview.url); delete preview.url; }
        delete preview.file; delete preview.entry;
        preview.mode='directory'; preview.listing=listing; preview.path=listing.path;
        cacheDirectoryPreview(preview); updatePreviewNavigation(preview); renderDirectoryPreview(preview);
        return;
      }
    }
    preview.checkFailures = 0;
    if (preview.file?.id === preview.job.artifact_id) {
      preview.entry.checkedAt = Date.now();
      await persistPreviewFile(preview,preview.entry);
      if (!previewCurrent(preview)) return;
      showFilePreviewCheck(preview);
    } else {
      $('file-preview-info').textContent = '正在加载预览…';
      const file = await readArtifact(preview.job.artifact_id);
      if (!previewCurrent(preview)) return;
      const scroll = $('file-preview-content').scrollTop;
      preview.lastChangeAt = Date.now();
      showPreviewFile(preview,await cachePreviewFile(preview,file));
      if (previewCurrent(preview) && preview.entry) $('file-preview-content').scrollTop = scroll;
    }
  } catch(error) {
    if (!previewCurrent(preview)) return;
    preview.checkFailures = (preview.checkFailures || 0) + 1;
    if (preview.file) {
      $('file-preview-info').textContent = '暂时无法检查，显示缓存';
      $('file-preview-info').title = error.message;
    } else {
      $('file-preview-info').textContent = '取回失败';
      $('file-preview-content').textContent = error.message;
      $('retry-file-preview').hidden = false;
    }
    // A network error must not leave an abandoned queued read on the device.
    if (preview.job && !terminal.has(preview.job.status)) api('jobs/' + preview.job.id + '/cancel',{}).catch(()=>{});
  } finally {
    preview.loading = false;
    flushFilePreviewUpdate(preview);
    if (previewCurrent(preview) && preview.file && supportsFilePreviewWatch(preview) && !preview.watchId) renewFilePreviewWatch(preview);
    if (previewCurrent(preview)) scheduleFilePreviewCheck(preview);
  }
}

function filePreviewCheckInterval(preview) {
  if (!state.devices.find(d => d.id === preview.deviceId)?.capabilities.conditional_files) return 60000;
  if (preview.checkFailures) return Math.min(60000,2500 * 2 ** Math.min(preview.checkFailures,5));
  const idle = Date.now() - (preview.lastChangeAt || Date.now());
  return idle < 60000 ? 2500 : idle < 180000 ? 5000 : idle < 600000 ? 15000 : 30000;
}

function supportsFilePreviewWatch(preview) {
  return !preview.watchUnsupported && !!state.devices.find(d => d.id === preview.deviceId)?.capabilities.file_watch;
}
function stopFilePreviewWatch(preview) {
  if (!preview?.watchId) return;
  const id=preview.watchId; delete preview.watchId; delete preview.watchExpiresAt;
  delete preview.pendingUpdate;
  api('files/watch',{id,device:preview.deviceId,path:preview.path,stop:true}).catch(()=>{});
  ensureStateStream();
}
async function renewFilePreviewWatch(preview) {
  if (!previewCurrent(preview) || document.hidden || preview.watchRenewing || !supportsFilePreviewWatch(preview)) return;
  if (!preview.watchId) preview.watchId='fw_'+crypto.randomUUID().replaceAll('-','');
  const id=preview.watchId; preview.watchRenewing=true;
  try {
    const reply=await api('files/watch',{id,device:preview.deviceId,path:preview.path});
    if (!previewCurrent(preview) || preview.watchId!==id || document.hidden) {
      api('files/watch',{id,device:preview.deviceId,path:preview.path,stop:true}).catch(()=>{}); return;
    }
    if (!reply.supported) { preview.watchUnsupported=true; delete preview.watchId; return; }
    preview.watchExpiresAt=reply.expires_at*1000;
    receiveFilePreviewUpdate(reply);
  } catch(error) {
    if (error.status===404) preview.watchUnsupported=true;
    if (preview.watchId===id) {delete preview.watchId;delete preview.watchExpiresAt;}
  } finally { preview.watchRenewing=false;ensureStateStream(); }
}
function flushFilePreviewUpdate(preview) {
  if (!previewCurrent(preview) || preview.loading || preview.watchLoading) return;
  const update=preview.pendingUpdate;delete preview.pendingUpdate;
  if(update)receiveFilePreviewUpdate(update);
}
async function receiveFilePreviewUpdate(update) {
  const preview=filePreview;
  if (!preview || !previewCurrent(preview) || !preview.watchId || document.hidden) return;
  if (!update) { if (preview.watchExpiresAt) {delete preview.watchExpiresAt;renewFilePreviewWatch(preview);} return; }
  if (update.id!==preview.watchId) return;
  // A slow OSS download must not swallow a newer pushed version.
  if (preview.loading || preview.watchLoading) {preview.pendingUpdate=update;return;}
  const metadata=update.file;
  if (!metadata || !preview.file) return;
  if (metadata.id===preview.file.id) {
    if (metadata.checked_at*1000>preview.entry.checkedAt) {
      preview.entry.checkedAt=metadata.checked_at*1000;
      preview.checkFailures=0;
      persistPreviewFile(preview,preview.entry);
    }
    // Confirmation of unchanged bytes still updates the visible check status.
    // Keep the document and its scripts intact when only metadata changes.
    if (!preview.checkFailures) showFilePreviewCheck(preview);
    return;
  }
  preview.watchLoading=true;
  try {
    const file=metadata.sha256===preview.file.sha256 ? {...preview.file,id:metadata.id,name:metadata.name} : await readArtifact(metadata.id,metadata);
    if (!previewCurrent(preview)) return;
    const scroll=$('file-preview-content').scrollTop;
    const entry=await cachePreviewFile(preview,file);
    if (!previewCurrent(preview)) return;
    preview.lastChangeAt=Date.now();preview.checkFailures=0;
    showPreviewFile(preview,entry);
    $('file-preview-content').scrollTop=scroll;
  } catch(error) {
    if (previewCurrent(preview)) $('file-preview-info').textContent='暂时无法更新，显示缓存';
  } finally {preview.watchLoading=false;flushFilePreviewUpdate(preview);}
}

function filePreviewWatchDelay(preview) {
  // Renew the 45-second lease with a 15-second margin. This request only keeps
  // the subscription alive; it neither asks the device to read nor hashes bytes.
  return Math.max(1000,Math.min(30000,(preview.watchExpiresAt || Date.now())-Date.now()-15000));
}
function scheduleFilePreviewCheck(preview) {
  clearTimeout(preview.checkTimer);
  if (!previewCurrent(preview) || !preview.file || document.hidden) return;
  preview.checkTimer = setTimeout(() => {
    if (preview.watchId && preview.watchExpiresAt>Date.now()) {
      renewFilePreviewWatch(preview).finally(()=>scheduleFilePreviewCheck(preview));
    } else fetchFilePreview(preview);
  },preview.watchId ? filePreviewWatchDelay(preview) : filePreviewCheckInterval(preview));
}

document.addEventListener('visibilitychange',() => {
  const preview=filePreview;if (!preview?.file) return;
  if (document.hidden) {clearTimeout(preview.checkTimer);stopFilePreviewWatch(preview);return;}
  preview.lastChangeAt=Date.now();
  if (supportsFilePreviewWatch(preview)) renewFilePreviewWatch(preview).finally(()=>scheduleFilePreviewCheck(preview));
  else if (Date.now() - preview.entry.checkedAt >= filePreviewCheckInterval(preview)) fetchFilePreview(preview);
  else scheduleFilePreviewCheck(preview);
});


function renderFilePreview(preview) {
  if (!previewCurrent(preview)) return;
  const container = $('file-preview-content'), file = preview.file;
  const target=JSON.stringify([preview.line||0,preview.fragment||'']);
  const navigate=preview.renderedTarget!==target;
  preview.renderedTarget=target;
  const ext = file.name.split('.').pop().toLowerCase();
  if (!preview.line && renderHtmlFile(container,file)) return;
  const next=document.createElement('div');
  const mime = {png:'image/png',jpg:'image/jpeg',jpeg:'image/jpeg',gif:'image/gif',webp:'image/webp',avif:'image/avif',bmp:'image/bmp'}[ext];
  if (mime) {
    let img=container.querySelector(':scope > img');
    if(!img){img=document.createElement('img');container.replaceChildren(img);}
    img.alt=file.name;
    const previous=preview.url;
    preview.url = URL.createObjectURL(new Blob([file.data],{type:mime})); img.src = preview.url;
    img.onerror = () => { if (previewCurrent(preview)) container.textContent = '浏览器无法预览此图片，请下载原文件查看。'; };
    if(previous)URL.revokeObjectURL(previous);
    return;
  }
  if (preview.url) { URL.revokeObjectURL(preview.url); preview.url = null; }
  const source = previewText(file.data);
  if (!source) { next.textContent = '此格式暂不支持预览，可下载原文件查看。';patchFilePreview(container,next);return; }
  if (source.truncated) {
    const note = document.createElement('p'); note.className = 'file-preview-notice';
    note.textContent = '文件较长，仅预览前 256 KiB / 5000 行，下载可获取完整原文件。'; next.append(note);
  }
  if (['md','markdown','mdown'].includes(ext) && !preview.line) {
    const article = document.createElement('article'); article.className = 'file-markdown message assistant';
    article.innerHTML = '<div class="message-body">' + richText(source.text,{deviceId:preview.deviceId,base:preview.path.slice(0,preview.path.lastIndexOf('/')) || '/',path:preview.path}) + '</div>';
    next.append(article);
    renderMath(article);
    patchFilePreview(container,next);
    renderDiagrams(container);
    if (navigate && preview.fragment) {
      const slug = value => value.toLowerCase().trim().replace(/[^\p{L}\p{N}\s_-]/gu,'').replace(/\s+/g,'-');
      const heading = [...container.querySelectorAll('h1,h2,h3,h4,h5,h6')].find(h => slug(h.textContent) === preview.fragment.toLowerCase());
      heading?.scrollIntoView({block:'start'});
    }
  } else {
    const pre = document.createElement('pre'); pre.className = 'file-source';
    pre.innerHTML = source.text.split('\n').map((line,index) => `<span class="file-source-line${index + 1 === preview.line ? ' highlighted' : ''}" data-line="${index + 1}">${esc(line) || '\n'}</span>`).join('');
    next.append(pre);
    patchFilePreview(container,next);
    if (preview.line) {
      const target = container.querySelector('.highlighted');
      if (target && navigate) target.scrollIntoView({block:'center'});
      else {
        if(!target){const note = document.createElement('p'); note.className = 'file-preview-notice'; note.textContent = '指定行号不在当前预览范围内。'; container.prepend(note);}
      }
    }
  }
}

document.addEventListener('click',event => {
  const link = event.target.closest('[data-file-link]');
  if (!link || event.defaultPrevented) return;
  event.preventDefault();
  try { openFilePreview(JSON.parse(link.dataset.fileLink),link); }
  catch(error) { toast(error.message); }
});
$('close-file-preview').addEventListener('click',() => closeFilePreview());
$('fullscreen-file-preview').addEventListener('click',() => { if (filePreview) setPreviewFullscreen(!$('file-preview').classList.contains('fullscreen')); });
$('retry-file-preview').addEventListener('click',() => { if (filePreview) filePreview.mode === 'directory' ? fetchDirectoryPreview(filePreview) : fetchFilePreview(filePreview); });
$('share-file-preview').addEventListener('click',()=>{if(filePreview?.file)openFileShare(filePreview.file.id,filePreview.file.name);});
$('download-file-preview').addEventListener('click',() => { if (filePreview?.file) saveArtifact(filePreview.file); });
document.addEventListener('keydown',event => {
  if (!filePreview || document.querySelector('dialog[open]')) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    if ($('file-preview').classList.contains('fullscreen')) { setPreviewFullscreen(false); $('fullscreen-file-preview').focus({preventScroll:true}); }
    else closeFilePreview();
  }
  if (event.key === 'Tab' && $('file-preview').getAttribute('aria-modal') === 'true') {
    const items = [...$('file-preview').querySelectorAll('button:not([disabled]),a[href],summary,[tabindex="0"]')].filter(el => el.getClientRects().length);
    const first = items[0], last = items.at(-1);
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus(); }
    else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
  }
});

function beginFilePreview(target, trigger) {
  if (!navigatingPreview && filePreview) {
    const {mode,deviceId,path,line,fragment,agentId} = filePreview;
    previewHistory.push({mode,deviceId,path,line,fragment,agentId});
    if (previewHistory.length > 40) previewHistory.shift();
  }
  const fullscreen=$('file-preview').classList.contains('fullscreen');
  closeFilePreview(false,true);
  const preview={...target,account:generation,trigger,lastChangeAt:Date.now()};
  filePreview=preview;
  $('file-preview').hidden=false;
  $('retry-file-preview').hidden=true;
  updatePreviewNavigation(preview);
  setPreviewFullscreen(fullscreen);
  $('close-file-preview').focus({preventScroll:true});
  return preview;
}

function updatePreviewNavigation(preview) {
  const session=preview.mode==='session', directory=preview.mode==='directory';
  $('file-preview-name').textContent=session ? '会话文件' : preview.path.split('/').pop() || preview.path;
  const agent=state.agents.find(a=>a.id===selected), device=state.devices.find(d=>d.id===preview.deviceId);
  const source=session ? sessionTitle(agent) || agent?.name || '会话' : preview.path;
  $('file-preview-source').textContent=(device?.name || '')+' · '+source;
  $('file-preview-source').title=source || '';
  $('preview-back').disabled=!previewHistory.length;
  document.querySelector('.file-preview-navigation').hidden=session && !previewHistory.length;
  $('preview-session').disabled=session;
  $('preview-parent').disabled=session || !preview.path || preview.path==='/';
  $('preview-refresh').hidden=!directory;
  $('preview-refresh').disabled=false;
  $('file-preview-toolbar').hidden=session;
  $('share-file-preview').hidden=session || directory;
  $('download-file-preview').hidden=session || directory;
}

function fileBrowserRow(link, name, detail='', aside='') {
  const folder=link.kind==='directory';
  return `<button class="file-browser-entry" type="button" data-file-link="${esc(JSON.stringify(link))}" title="${esc(link.path)}">${icon(folder ? 'folder':'file')}<span><strong>${esc(name)}</strong>${detail ? `<small>${esc(detail)}</small>`:''}</span>${aside ? `<em>${esc(aside)}</em>`:''}${folder ? icon('right'):''}</button>`;
}

function pathFromCode(text, context) {
  // Inline code often contains commands or examples; only treat standalone paths as files.
  if (!text || /[\s<>|*?=]/.test(text) || text.includes('://')) return null;
  if (!/^(?:\.{0,2}\/|~\/)/.test(text) && !text.includes('/') && !/^(?:\.[\w.-]+|[\w\p{L}.-]+\.[a-zA-Z0-9]{1,16}(?::\d+(?::\d+)?)?|README|Dockerfile|Makefile|LICENSE)$/u.test(text)) return null;
  return localFileLink(text,context);
}

function sessionFileReferences(agent) {
  const context={deviceId:agent.device_id,base:agent.cwd}, refs=new Map();
  const ordered=[...messages.values()].sort((a,b)=>a.created_at-b.created_at);
  for (const message of ordered) {
    const content=message.content || '', key=JSON.stringify([agent.id,message.id,agent.cwd]);
    let cached=messageFileReferences.get(key);
    if (!cached || cached.content!==content) {
      const links=[];
      const walk=tokens=>{
        let inLink=false;
        for (const token of tokens) {
          let link=null;
          if (token.type==='link_open') { link=localFileLink(token.attrGet('href'),context); inLink=true; }
          if (token.type==='link_close') inLink=false;
          if (token.type==='code_inline') link=pathFromCode(token.content,context);
          if (link?.deviceId) links.push(link);
          if (token.type==='text' && !inLink) {
            for (const match of token.content.matchAll(/(?:^|[\s（(，,：:])((?:~\/|\.{1,2}\/|\/)?(?:[\p{L}\p{N}_.@+-]+\/)*[\p{L}\p{N}_@+-]+\.[a-zA-Z][a-zA-Z0-9]{0,15}(?::\d+(?::\d+)?)?)(?=$|[\s，,。.;；:：)）])/gu)) {
              const path=pathFromCode(match[1],context);
              if (path) links.push(path);
            }
          }
          if (token.children) walk(token.children);
        }
      };
      walk(markdown.parse(content,{}));
      cached={content,links}; messageFileReferences.set(key,cached);
      if (messageFileReferences.size>1000) messageFileReferences.delete(messageFileReferences.keys().next().value);
    }
    for (const link of cached.links) {
      if (link.path===agent.cwd) continue;
      refs.delete(link.path);refs.set(link.path,link);
    }
  }
  return [...refs.values()].reverse();
}

function openSessionFiles(trigger) {
  const agent=state.agents.find(a=>a.id===selected);
  if (!signedIn || !agent) return;
  if (filePreview?.mode==='session' && filePreview.agentId===selected) return;
  const preview=beginFilePreview({mode:'session',agentId:selected,deviceId:agent.device_id},trigger);
  renderSessionFiles(preview);
}

function renderSessionFiles(preview) {
  if (!previewCurrent(preview)) return;
  const agent=state.agents.find(a=>a.id===preview.agentId);
  if (!agent) return;
  const refs=sessionFileReferences(agent),attachments=new Map();
  for (const message of messages.values()) for (const file of [...(message.files || []),...(message.images || [])]) attachments.set(file.id,file);
  const signature=JSON.stringify([agent.cwd,refs,[...attachments.values()],$('load-older').hidden]);
  if (preview.signature===signature) return;
  preview.signature=signature;
  const cwd={deviceId:agent.device_id,path:agent.cwd,kind:'directory'};
  const relative=path=>path.startsWith(agent.cwd.replace(/\/$/,'')+'/') ? path.slice(agent.cwd.replace(/\/$/,'').length+1) : path;
  $('file-preview-content').innerHTML=`<section class="file-browser-section"><h3>工作目录</h3>${fileBrowserRow(cwd,agent.cwd.split('/').pop() || '/',agent.cwd)}</section><section class="file-browser-section"><h3>问答中的文件${refs.length ? ' · '+refs.length:''}</h3>${refs.map(link=>fileBrowserRow(link,link.path.split('/').pop() || '/',relative(link.path),link.line ? '第 '+link.line+' 行':'')).join('') || '<p class="file-browser-note">消息中出现的文件链接和路径会显示在这里。</p>'}${!$('load-older').hidden ? '<p class="file-browser-note">加载更早的消息可查看其中提到的文件。</p>':''}</section>`;
  if (attachments.size) $('file-preview-content').insertAdjacentHTML('beforeend',`<section class="file-browser-section"><h3>上传的附件</h3>${[...attachments.values()].map(file=>`<a class="file-browser-entry" href="/file#${encodeURIComponent(file.id)}" target="_blank" rel="noopener noreferrer" title="新页面预览">${icon('file')}<span><strong>${esc(file.name)}</strong></span><em>打开 ↗</em></a>`).join('')}</section>`);
  $('file-preview-info').textContent='';
}

async function openDirectoryPreview(link,trigger) {
  if (!signedIn || !link.deviceId || !state.devices.some(d=>d.id===link.deviceId)) return;
  if (filePreview?.mode==='directory' && filePreview.deviceId===link.deviceId && filePreview.path===link.path) return;
  const preview=beginFilePreview({...link,mode:'directory'},trigger);
  const cached=directoryPreviewCache.get(filePreviewCacheKey(preview));
  if (cached && Date.now()-cached.time<15000) {
    preview.listing=cached.listing;renderDirectoryPreview(preview);return;
  }
  await fetchDirectoryPreview(preview);
}

function cacheDirectoryPreview(preview) {
  directoryPreviewCache.set(filePreviewCacheKey(preview),{listing:preview.listing,time:Date.now()});
  if (directoryPreviewCache.size>30) directoryPreviewCache.delete(directoryPreviewCache.keys().next().value);
}

async function fetchDirectoryPreview(preview,more=false) {
  if (!previewCurrent(preview) || preview.loading) return;
  preview.loading=true;
  $('preview-refresh').disabled=true;
  $('retry-file-preview').hidden=true;
  $('file-preview-info').textContent='正在读取目录…';
  const moreButton=$('file-preview-content').querySelector('[data-directory-more]');
  if (moreButton) moreButton.disabled=true;
  try {
    const job=await api('jobs',{kind:'directory_list',device:preview.deviceId,path:preview.path,include_files:true,after:more ? preview.listing?.next_cursor || '':''});
    preview.job=job;
    if (!previewCurrent(preview)) {
      if (!terminal.has(job.status)) api('jobs/'+job.id+'/cancel',{}).catch(()=>{});
      return;
    }
    while (!terminal.has(preview.job.status)) {
      await new Promise(resolve=>{ const timer=setTimeout(resolve,500);preview.wake=()=>{clearTimeout(timer);resolve();}; });
      preview.wake=null;
      if (!previewCurrent(preview)) return;
      preview.job=await api('jobs/'+job.id);
      if (!previewCurrent(preview)) return;
    }
    if (preview.job.status!=='succeeded') throw new Error(preview.job.error || '无法读取目录');
    const listing=JSON.parse(preview.job.output);
    if (!Array.isArray(listing.entries)) throw new Error('目录结果无效');
    if (more) listing.entries=[...preview.listing.entries,...listing.entries];
    preview.listing=listing;preview.path=listing.path;
    cacheDirectoryPreview(preview);updatePreviewNavigation(preview);renderDirectoryPreview(preview);
  } catch(error) {
    if (!previewCurrent(preview)) return;
    $('file-preview-info').textContent='目录读取失败';
    if (!preview.listing) $('file-preview-content').textContent=error.message;
    else $('file-preview-info').textContent=error.message;
    $('retry-file-preview').hidden=false;
    if (preview.job && !terminal.has(preview.job.status)) api('jobs/'+preview.job.id+'/cancel',{}).catch(()=>{});
  } finally {
    preview.loading=false;
    if (previewCurrent(preview)) {
      $('preview-refresh').disabled=false;
      if (moreButton?.isConnected) moreButton.disabled=false;
    }
  }
}

function renderDirectoryPreview(preview) {
  if (!previewCurrent(preview)) return;
  const listing=preview.listing,container=$('file-preview-content'),scroll=container.scrollTop;
  const entries=[...listing.entries].sort((a,b)=>(b.kind==='directory')-(a.kind==='directory') || a.name.localeCompare(b.name));
  container.innerHTML=entries.map(entry=>{
    const path=listing.path.replace(/\/$/,'')+'/'+entry.name;
    if (!['directory','file'].includes(entry.kind)) return `<div class="file-browser-entry">${icon('file')}<span><strong>${esc(entry.name)}</strong><small>此类型无法预览</small></span></div>`;
    return fileBrowserRow({deviceId:preview.deviceId,path,kind:entry.kind},entry.name,'',entry.kind==='file' ? size(entry.size):'');
  }).join('') || '<p class="file-browser-note">此目录为空。</p>';
  if (listing.next_cursor) container.insertAdjacentHTML('beforeend','<button type="button" class="button secondary directory-load-more" data-directory-more>加载更多</button>');
  container.scrollTop=scroll;
  $('file-preview-info').textContent=entries.length+' 项'+(listing.next_cursor ? ' · 还有更多':'');
  $('preview-parent').disabled=listing.parent===listing.path;
}

$('session-files').addEventListener('click',event=>openSessionFiles(event.currentTarget));
$('conversation-meta').addEventListener('click',event=>{
  const agent=state.agents.find(a=>a.id===selected);
  if (agent?.cwd) openDirectoryPreview({deviceId:agent.device_id,path:agent.cwd},event.currentTarget);
});
$('preview-session').addEventListener('click',event=>openSessionFiles(event.currentTarget));
$('preview-parent').addEventListener('click',event=>{
  const preview=filePreview;
  if (!preview?.path) return;
  const parent=preview.listing?.parent || preview.path.slice(0,preview.path.lastIndexOf('/')) || '/';
  openDirectoryPreview({deviceId:preview.deviceId,path:parent},event.currentTarget);
});
$('preview-refresh').addEventListener('click',()=>{ if (filePreview?.mode==='directory') fetchDirectoryPreview(filePreview); });
$('preview-back').addEventListener('click',event=>{
  const target=previewHistory.pop();if (!target) return;
  navigatingPreview=true;
  try {
    if (target.mode==='session') openSessionFiles(event.currentTarget);
    else if (target.mode==='directory') openDirectoryPreview(target,event.currentTarget);
    else openFilePreview(target,event.currentTarget);
  } finally { navigatingPreview=false; }
});
$('file-preview-content').addEventListener('click',event=>{
  if (event.target.closest('[data-directory-more]') && filePreview?.mode==='directory') fetchDirectoryPreview(filePreview,true);
});
