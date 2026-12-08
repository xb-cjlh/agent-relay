'use strict';

// Each stream owns its baseline. History GETs and UI edits cannot corrupt append offsets.
window.RelayConversationStream = class {
  constructor(agent, onUpdate, onStatus, onDenied, options={}) {
    this.agent = agent; this.onUpdate = onUpdate; this.onStatus = onStatus; this.onDenied = onDenied; this.options = options;
    this.known = new Map(); this.versions = {}; this.metadata = {}; this.cursor = ''; this.closed = false; this.paused = false; this.operation = 0;
    this.ready = new Promise(resolve => { this.resolveReady = resolve; });
    this.initialize();
  }
  async initialize() {
    const cached = await window.RelayViewCache?.get(this.options.owner,'conversation',this.agent);
    if (this.closed) return;
    if (cached && Array.isArray(cached.messages) && cached.versions) {
      this.known = new Map(cached.messages.map(m=>[m.id,m])); this.versions=cached.versions;
      this.metadata=cached.metadata || {}; this.cursor=cached.cursor || '';
      this.options.onRestore?.(cached); this.resolveReady();
    }
    this.initialized = true; if (!this.paused) this.resume();
  }
  export() { return {messages:[...this.known.values()],versions:this.versions,metadata:this.metadata,cursor:this.cursor}; }
  remember(messages,versions={}) {
    for (const message of messages) this.known.set(message.id,structuredClone(message));
    Object.assign(this.versions,versions); this.options.onSave?.();
  }
  static patch(message, ops) {
    const next = structuredClone(message);
    for (const op of ops) {
      if (!Array.isArray(op.path) || !op.path.length || op.path.some(key => ['__proto__','prototype','constructor'].includes(key))) throw new Error('Invalid message patch');
      let parent = next;
      for (const key of op.path.slice(0,-1)) {
        if (parent == null || !Object.hasOwn(parent,key)) throw new Error('Missing patch target');
        parent = parent[key];
      }
      const key = op.path.at(-1);
      if (op.op === 'append') {
        if (typeof parent[key] !== 'string' || parent[key].length !== op.offset) throw new Error('Stale message patch');
        parent[key] += op.value;
      } else if (op.op === 'set') parent[key] = structuredClone(op.value);
      else if (op.op === 'remove') {
        if (Array.isArray(parent)) parent.splice(key,1); else delete parent[key];
      } else throw new Error('Unknown message patch');
    }
    return next;
  }
  receive(data,snapshot,cursor) {
    let changed,removed;
    if (snapshot) {
      const ids=new Set(data.message_ids || data.messages.map(m=>m.id));
      removed=[...(data.removed_ids || []),...(data.suppressed_message_ids || []),...[...this.known.keys()].filter(id=>!ids.has(id))];
      for (const id of removed) {this.known.delete(id);delete this.versions[id];}
      for (const m of data.messages) this.known.set(m.id,m);
      // Keep a continuous suffix: retaining an older disconnected segment would
      // restore a history gap when the user returns to this cached conversation.
      let suffix=true;
      for (const id of [...ids].reverse()) {
        if (!this.known.has(id)) suffix=false;
        else if (!suffix) this.known.delete(id);
      }
      // Hash reconciliation can omit unchanged message bodies.
      changed=[...this.known.values()];
      this.metadata={...data};delete this.metadata.messages;delete this.metadata.message_versions;
    } else {
      const pending=new Map();
      for (const patch of data.patches || []) {
        const previous=this.known.get(patch.id);if (!previous) throw new Error('Missing message baseline');
        pending.set(patch.id,window.RelayConversationStream.patch(previous,patch.ops));
      }
      for (const m of data.messages || []) pending.set(m.id,m);
      removed=data.removed_ids || [];
      for (const id of removed) {this.known.delete(id);delete this.versions[id];}
      for (const [id,m] of pending)this.known.set(id,m);
      changed=[...pending.values()];Object.assign(this.metadata,data.metadata || {});
    }
    Object.assign(this.versions,data.message_versions || {});
    if (snapshot) for (const id of Object.keys(this.versions)) if (!this.known.has(id)) delete this.versions[id];
    this.cursor=cursor;
    this.onUpdate(structuredClone({messages:changed,removed_ids:removed,metadata:snapshot?this.metadata:data.metadata || {}}),snapshot);
    this.onStatus(true);this.resolveReady();this.options.onSave?.();
  }
  async sync() {
    if (this.closed || this.paused || this.syncing) return;
    this.syncing=true;const version=this.operation;
    this.abort=new AbortController();
    try {
      const response=await fetch('/api/agents/'+encodeURIComponent(this.agent)+'/messages/sync',{
        method:'POST',credentials:'same-origin',headers:{'Content-Type':'application/json','X-Relay-Request':'1'},
        body:JSON.stringify({versions:this.versions}),signal:this.abort.signal
      });
      if (!response.ok) {if (response.status===401) {this.close();this.onDenied();} throw new Error('Conversation sync failed');}
      const data=await response.json();
      if (this.closed || this.paused || version!==this.operation)return;
      this.receive(data,true,data.cursor);
    } catch(error) {
      if (!this.closed && !this.paused && version===this.operation) {this.onStatus(false);this.retry=setTimeout(()=>this.resume(),1500);}
    } finally {
      this.syncing=false;this.abort=null;
      if (!this.closed && !this.paused && !this.retry) {if(version!==this.operation)this.resume();else if(this.cursor)this.connect();}
    }
  }
  resume() {
    this.paused=false;
    if (this.closed || !this.initialized || this.source || this.syncing) return;
    clearTimeout(this.retry);this.retry=null;
    if (!this.cursor)this.sync();else this.connect();
  }
  connect() {
    if (this.closed || this.paused || this.source)return;
    const source=new EventSource('/api/agents/'+encodeURIComponent(this.agent)+'/messages/stream?cached=1&cursor='+encodeURIComponent(this.cursor));
    this.source=source;
    const receive=(event,snapshot)=>{
      if(this.source!==source || this.closed)return;
      try {this.receive(JSON.parse(event.data),snapshot,event.lastEventId);}
      catch {this.resync();}
    };
    source.addEventListener('snapshot',event=>receive(event,true));
    source.addEventListener('delta',event=>receive(event,false));
    source.addEventListener('ready',event=>{
      if(this.source!==source)return;
      this.cursor=event.lastEventId;this.onStatus(true);this.resolveReady();this.options.onSave?.();
    });
    source.addEventListener('reset',()=>{if(this.source===source)this.resync();});
    source.addEventListener('access-denied',()=>{if(this.source===source){this.close();this.onDenied();}});
    source.onerror=()=>{if(this.source===source){this.onStatus(false);if(source.readyState===2)this.resync();}};
  }
  resync() {
    this.pause();this.cursor='';this.paused=false;this.sync();
  }
  pause() {this.paused=true;this.operation=(this.operation||0)+1;clearTimeout(this.retry);this.retry=null;this.abort?.abort();this.source?.close();this.source=null;}
  close() {this.closed=true;this.pause();this.resolveReady();}
};
