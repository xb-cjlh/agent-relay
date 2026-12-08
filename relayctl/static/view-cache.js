'use strict';

// Account-scoped, disposable view cache. Server cursors and hashes validate it.
window.RelayViewCache = new class {
  constructor() {
    this.memory = new Map(); this.blocked = new Set(); this.pending = new Map(); this.epochs = new Map();
    this.limit = 32 * 1024 * 1024; this.entries = 40; this.ttl = 7 * 86400000;
    this.channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel('relay-view-cache') : null;
    if (this.channel) this.channel.onmessage = event => { if (event.data?.clear) this.clear(event.data.clear,false); };
  }
  key(owner,kind,key) { return JSON.stringify([owner,kind,key]); }
  async checksum(value) {
    const bytes=new TextEncoder().encode(JSON.stringify(value));
    return [...new Uint8Array(await crypto.subtle.digest('SHA-256',bytes))].map(b=>b.toString(16).padStart(2,'0')).join('');
  }
  activate(owner) { this.blocked.delete(owner); }
  async db() {
    if (!this.database) this.database = new Promise(resolve => {
      try {
        const request = indexedDB.open('relay-view-cache',1);
        request.onupgradeneeded = () => request.result.createObjectStore('views',{keyPath:'key'});
        request.onsuccess = () => { const db=request.result; db.onversionchange=()=>db.close(); resolve(db); };
        request.onerror = request.onblocked = () => resolve(null);
      } catch { resolve(null); }
    });
    return this.database;
  }
  async transaction(mode,work) {
    const db = await this.db(); if (!db) return null;
    return new Promise(resolve => {
      try {
        const tx=db.transaction('views',mode),store=tx.objectStore('views'); let value=null;
        tx.oncomplete=()=>resolve(value);tx.onerror=tx.onabort=()=>resolve(null);
        work(store,result=>{value=result;});
      } catch { resolve(null); }
    });
  }
  trim() {
    let bytes=[...this.memory.values()].reduce((sum,r)=>sum+r.bytes,0);
    for (const [key,row] of this.memory) {
      if (bytes<=this.limit && this.memory.size<=this.entries) break;
      this.memory.delete(key); bytes-=row.bytes;
    }
  }
  async get(owner,kind,id) {
    if (!owner || this.blocked.has(owner)) return null;
    const epoch=this.epochs.get(owner) || 0;
    const key=this.key(owner,kind,id);
    let row=this.memory.get(key);
    if (!row) {
      row=await this.transaction('readonly',(store,result)=>{store.get(key).onsuccess=e=>result(e.target.result);});
      try {if(row && row.checksum!==await this.checksum(row.value))return null;}catch{return null;}
    }
    if (this.blocked.has(owner) || epoch!==(this.epochs.get(owner) || 0) || !row || row.version!==1 || row.owner!==owner || Date.now()-row.usedAt>this.ttl) return null;
    this.memory.delete(key);this.memory.set(key,row);this.trim();
    return structuredClone(row.value);
  }
  put(owner,kind,id,value) {
    if (!owner || this.blocked.has(owner)) return;
    const key=this.key(owner,kind,id);
    const copy=structuredClone(value),bytes=JSON.stringify(copy).length*2;
    if (bytes>this.limit/2) return; // Large histories remain usable in the active view.
    const row={key,owner,version:1,epoch:this.epochs.get(owner) || 0,usedAt:Date.now(),bytes,value:copy};
    this.memory.delete(key);this.memory.set(key,row);this.trim();this.pending.set(key,row);
    clearTimeout(this.timer);this.timer=setTimeout(()=>this.flush(),400);
  }
  async flush() {
    clearTimeout(this.timer);
    const rows=[...this.pending.values()];this.pending.clear();
    try {await Promise.all(rows.map(async row=>{row.checksum=await this.checksum(row.value);}));}catch{return;}
    await this.transaction('readwrite',store=>{
      for (const row of rows) if (!this.blocked.has(row.owner) && row.epoch===(this.epochs.get(row.owner) || 0)) store.put(row);
      store.getAll().onsuccess=event=>{
        const all=event.target.result.sort((a,b)=>b.usedAt-a.usedAt);let bytes=0,count=0;
        for (const row of all) {
          bytes+=row.bytes;count++;
          if (this.blocked.has(row.owner)||Date.now()-row.usedAt>this.ttl||bytes>this.limit||count>this.entries)store.delete(row.key);
        }
      };
    });
  }
  async clear(owner,broadcast=true) {
    if (!owner) return;
    this.blocked.add(owner);
    this.epochs.set(owner,(this.epochs.get(owner) || 0)+1);
    for (const [key,row] of this.memory) if (row.owner===owner) this.memory.delete(key);
    for (const [key,row] of this.pending) if (row.owner===owner) this.pending.delete(key);
    if (broadcast) this.channel?.postMessage({clear:owner});
    await this.transaction('readwrite',store=>{store.openCursor().onsuccess=event=>{
      const cursor=event.target.result;if (!cursor) return;
      if (cursor.value.owner===owner)cursor.delete();cursor.continue();
    };});
  }
};
