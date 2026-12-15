'use strict';

// Update individual text nodes so streaming never replaces a scrolled log.
window.RelayToolActivity = (() => {
  const panel = document.getElementById('tool-activity');
  const log = document.getElementById('tool-activity-log');
  const status = document.getElementById('tool-activity-status');
  const latest = document.getElementById('tool-activity-latest');
  const followButton = document.getElementById('tool-activity-follow');
  let rows = [], context = {}, touched = false, following = true;
  const label = entry => ({succeeded:'完成',failed:'失败',cancelled:'已停止'}[entry.status] || (context.active && context.online ? '运行中' : '未确认结束'));
  const time = stamp => new Date(stamp * 1000).toLocaleTimeString('zh-CN',{hour12:false});
  const text = (node,value) => { if (node.textContent !== value) node.textContent = value; };
  const bottom = () => { log.scrollTop = log.scrollHeight; following = true; followButton.hidden = true; };

  function updateStatus() {
    if (panel.hidden) return;
    const last = rows.reduce((a,b) => !a || b.updated_at > a.updated_at ? b : a,null);
    const running = rows.filter(row => row.status === 'running').length;
    const age = last ? Math.max(0,Math.floor(Date.now()/1000-last.updated_at)) : 0;
    const ago = age < 2 ? '刚刚' : age < 60 ? `${age} 秒前` : `${Math.floor(age/60)} 分钟前`;
    text(status,!context.online ? '连接中断' : context.active ? running ? `${running} 项执行中` : '等待下一步' : '已结束');
    status.classList.toggle('running',!!context.active && !!context.online);
    text(latest,last ? `${last.name} · ${label(last)} · 最近更新 ${ago}` : context.supported ? '等待工具调用…' : '升级此设备 Relay 后可查看工具调用');
  }
  function clear() {
    rows = []; context = {}; touched = false; following = true;
    panel.hidden = true; panel.open = false; log.replaceChildren();
    followButton.hidden = true;
  }
  function update(entries, next) {
    context = next; rows = Array.isArray(entries) ? entries : [];
    panel.hidden = !rows.length && !context.active;
    if (panel.hidden) return;
    if (!touched && context.active && context.supported) panel.open = true;
    const wasFollowing = following;
    const existing = new Map([...log.children].map(node => [node.dataset.id,node]));
    let cursor = log.firstElementChild, changed = false;
    for (const entry of rows) {
      let node = existing.get(entry.id);
      if (!node) {
        node = document.createElement('details'); node.className = 'tool-entry'; node.dataset.id = entry.id;
        node.innerHTML = '<summary><span class="tool-entry-state"></span><strong></strong><span class="tool-entry-command"></span><time></time></summary><div class="tool-entry-body"><pre class="tool-entry-input"></pre><pre class="tool-entry-output"></pre></div>';
        node.open = entry.status === 'running'; changed = true;
      }
      const signature = JSON.stringify([entry,label(entry)]);
      if (node.dataset.signature !== signature) {
        node.dataset.signature = signature; node.dataset.status = entry.status; changed = true;
        text(node.querySelector('.tool-entry-state'),label(entry));
        text(node.querySelector('strong'),entry.name);
        text(node.querySelector('.tool-entry-command'),(entry.input || '').replace(/\s+/g,' '));
        text(node.querySelector('time'),time(entry.started_at));
        text(node.querySelector('.tool-entry-input'),entry.input || '');
        text(node.querySelector('.tool-entry-output'),entry.output || (entry.status === 'running' ? '等待输出…' : ''));
      }
      if (node !== cursor) log.insertBefore(node,cursor);
      cursor = node.nextElementSibling; existing.delete(entry.id);
    }
    for (const node of existing.values()) { node.remove(); changed = true; }
    if (changed && wasFollowing && panel.open) bottom();
    else if (changed && panel.open) followButton.hidden = false;
    updateStatus();
  }
  panel.querySelector('summary').addEventListener('click',() => { touched = true; });
  panel.addEventListener('toggle',() => { if (panel.open && following) bottom(); });
  log.addEventListener('scroll',() => {
    following = log.scrollHeight-log.scrollTop-log.clientHeight < 28;
    followButton.hidden = following;
  },{passive:true});
  followButton.addEventListener('click',bottom);
  setInterval(updateStatus,1000);
  return {update,clear};
})();
