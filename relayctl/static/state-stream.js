'use strict';

window.RelayStateStream = class {
  constructor(params, onUpdate, onStatus, onDenied, onClosed, options={}) {
    this.key=params.toString();this.onUpdate=onUpdate;this.onStatus=onStatus;this.onDenied=onDenied;this.onClosed=onClosed;this.options=options;
    this.cursor='';this.closed=false;this.paused=false;this.operation=0;this.value=null;this.revisions={};
    this.ready=new Promise(resolve=>{this.resolveReady=resolve;});this.initialize();
  }
  async initialize() {
    const cached=await window.RelayViewCache?.get(this.options.owner,'state',this.key);
    if(this.closed)return;
    // A refresh after a write must preserve the live view and its selection.
    // Restoring an older cached list here can undo the just-completed action.
    const liveSeed=this.options.force && this.options.seed?.value ? this.options.seed : null;
    const seed=liveSeed || cached || this.options.seed;
    if(seed?.value && seed.revisions) {
      this.value=seed.value;this.revisions=seed.revisions;
      this.cursor=seed.key===this.key && !this.options.force ? seed.cursor || '':'';
      if(seed===cached)this.onUpdate(structuredClone(this.value),true);
    }
    this.initialized=true;if(!this.paused)this.resume();
  }
  export() {return {key:this.key,value:this.value,revisions:this.revisions,cursor:this.cursor};}
  save() {if(this.value)window.RelayViewCache?.put(this.options.owner,'state',this.key,this.export());}
  static key(collection, value) {
    return collection === 'directories' ? JSON.stringify([value.device_id,value.cwd]) : value.id;
  }
  static apply(previous, delta) {
    const next = window.RelayConversationStream.patch(previous,delta.ops || []);
    for (const [name,change] of Object.entries(delta.collections || {})) {
      if (!['devices','agents','jobs','artifacts','directories'].includes(name)) throw new Error('Unknown state collection');
      const values = new Map((previous[name] || []).map(value => [this.key(name,value),value]));
      for (const id of change.removed_ids || []) values.delete(id);
      for (const value of change.added || []) values.set(this.key(name,value),value);
      for (const patch of change.patches || []) {
        if (!values.has(patch.id)) throw new Error('Missing state baseline');
        values.set(patch.id,window.RelayConversationStream.patch(values.get(patch.id),patch.ops));
      }
      const order = change.order || [...values.keys()];
      if (order.length !== values.size || new Set(order).size !== values.size || order.some(id => !values.has(id))) throw new Error('Invalid state order');
      next[name] = order.map(id => values.get(id));
    }
    return next;
  }
  receive(data,snapshot,cursor) {
    const versions=data.cache_revisions || {};
    let next;
    if(snapshot) {
      next={...data};delete next.cache_revisions;delete next.cursor;this.revisions=versions;
    } else {
      next=window.RelayStateStream.apply(this.value || {},data);
      for(const [name,change] of Object.entries(data.collections || {})) {
        this.revisions[name] ||= {};
        for(const id of change.removed_ids || [])delete this.revisions[name][id];
      }
      for(const op of data.ops || [])if(op.op==='remove' && op.path.length===1)delete this.revisions.metadata?.[op.path[0]];
      for(const [name,values] of Object.entries(versions))Object.assign(this.revisions[name] ||= {},values);
    }
    this.value=next;this.cursor=cursor;this.onUpdate(structuredClone(next),false);this.onStatus(true);this.resolveReady();this.save();
  }
  async sync() {
    if(this.closed || this.paused || this.syncing)return;
    this.syncing=true;const version=this.operation;this.abort=new AbortController();
    try {
      const response=await fetch('/api/state/sync?'+this.key,{method:'POST',credentials:'same-origin',headers:{'Content-Type':'application/json','X-Relay-Request':'1'},body:JSON.stringify({versions:this.revisions}),signal:this.abort.signal});
      if(!response.ok){if(response.status===401){this.close();this.onDenied();}throw new Error('State sync failed');}
      const data=await response.json();
      if(this.closed || this.paused || version!==this.operation)return;
      this.receive(data,false,data.cursor);
    } catch(error) {
      if(!this.closed && !this.paused && version===this.operation){this.onStatus(false);this.resolveReady();this.retry=setTimeout(()=>this.resume(),1500);}
    } finally {
      this.syncing=false;this.abort=null;
      if(!this.closed && !this.paused && !this.retry){if(version!==this.operation)this.resume();else if(this.cursor)this.connect();}
    }
  }
  resume() {
    this.paused=false;
    if(this.closed || !this.initialized || this.source || this.syncing)return;
    clearTimeout(this.retry);this.retry=null;
    if(!this.cursor)this.sync();else this.connect();
  }
  connect() {
    if(this.closed || this.paused || this.source)return;
    const source=new EventSource('/api/state/stream?'+this.key+'&cached=1&cursor='+encodeURIComponent(this.cursor));this.source=source;
    const receive=(event,snapshot)=>{
      if(this.source!==source || this.closed)return;
      try{this.receive(JSON.parse(event.data),snapshot,event.lastEventId);}catch{this.resync();}
    };
    source.addEventListener('snapshot',event=>receive(event,true));source.addEventListener('delta',event=>receive(event,false));
    source.addEventListener('ready',event=>{if(this.source===source){this.cursor=event.lastEventId;this.onStatus(true);this.resolveReady();this.save();}});
    source.addEventListener('reset',()=>{if(this.source===source)this.resync();});
    source.addEventListener('access-denied',()=>{if(this.source===source){this.close();this.onDenied();}});
    source.onerror=()=>{if(this.source===source){this.onStatus(false);if(source.readyState===2)this.resync();}};
  }
  resync() {this.pause();this.cursor='';this.paused=false;this.sync();}
  pause() {this.paused=true;this.operation++;clearTimeout(this.retry);this.retry=null;this.abort?.abort();this.source?.close();this.source=null;this.save();}
  close() {this.closed=true;this.pause();this.resolveReady();}
};
