// Loaded only by Relay for Mac, before the hosted application scripts.
// Ordinary browsers keep the original site and its OSS behavior unchanged.
(() => {
  'use strict';
  const pending=new Map(), abandoned=new Map(), listeners=new Set(), handles=new Set();let sequence=0;
  const rpc=(method,args={})=>new Promise((resolve,reject)=>{
    const id=++sequence;
    const timer=setTimeout(()=>{pending.delete(id);reject(Error('文件连接超时'));if(method==='fast_file'){abandoned.set(id,args.id);rpc('close_file',{id:args.id}).catch(()=>{});}},15000);
    pending.set(id,{resolve,reject,timer});
    try{window.webkit.messageHandlers.relay.postMessage({id,method,args});}catch(error){clearTimeout(timer);pending.delete(id);reject(error);}
  });
  function serverSettings(){
    const form=document.getElementById('desktop-server-form');if(!form)return;
    form.hidden=false;
    const input=document.getElementById('desktop-server-url'),status=document.getElementById('desktop-server-error'),button=form.querySelector('button');
    input.value=location.origin;
    form.addEventListener('submit',async event=>{
      event.preventDefault();status.textContent='';button.disabled=true;
      try{await rpc('set_server',{server:input.value.trim()});}
      catch(error){status.textContent=error.message;button.disabled=false;}
    });
  }
  window.__relayReply=value=>{
    const item=pending.get(value.id);if(!item){const id=abandoned.get(value.id);if(id){abandoned.delete(value.id);rpc('close_file',{id}).catch(()=>{});}return;}pending.delete(value.id);clearTimeout(item.timer);
    value.error?item.reject(Error(value.error)):item.resolve(value.result);
  };
  window.__relayEvent=value=>listeners.forEach(fn=>fn(value));
  const decode=value=>{const text=atob(value.base64),bytes=new Uint8Array(text.length);for(let i=0;i<text.length;i++)bytes[i]=text.charCodeAt(i);return {...value,data:bytes.buffer};};
  const nativeId=id=>/^file_native[a-f0-9]{32}$/.test(id||'');
  const fetchOriginal=window.fetch.bind(window);
  // The existing /file page can render a native file without exporting it.
  window.fetch=async(input,options)=>{
    const url=new URL(input instanceof URL?input.href:typeof input==='string'?input:input.url,location.href);
    const match=/^\/api\/(file-preview|files)\/(file_native[a-f0-9]{32})$/.exec(url.pathname);
    if(url.origin!==location.origin||!match)return fetchOriginal(input,options);
    const file=decode(await rpc('native_file',{id:match[2]}));handles.add(file.id);
    if(match[1]==='files')return new Response(file.data,{headers:{'Content-Type':'application/octet-stream'}});
    const now=Date.now()/1000;
    return new Response(JSON.stringify({...file,base64:undefined,data:undefined,storage:'local',created_at:now,expires_at:now+86400,url:location.origin+'/api/files/'+file.id}),{headers:{'Content-Type':'application/json'}});
  };
  function install(){
    if(typeof cachedPreviewFile!=='function'||typeof showPreviewFile!=='function')return false;
    const cachedOriginal=cachedPreviewFile,showOriginal=showPreviewFile,fetchPreviewOriginal=fetchFilePreview;
    const persistOriginal=persistPreviewFile,renewOriginal=renewFilePreviewWatch,stopOriginal=stopFilePreviewWatch,supportsOriginal=supportsFilePreviewWatch,shareOriginal=openFileShare;
    const entry=(preview,file)=>({key:filePreviewCacheKey(preview),owner:currentUser.id,file,fetchedAt:Date.now(),checkedAt:Date.now(),usedAt:Date.now()});
    const update=async preview=>{
      const file=decode(await rpc('native_file',{id:preview.nativeId}));
      if(!previewCurrent(preview))return;
      const scroll=$('file-preview-content').scrollTop;
      showPreviewFile(preview,entry(preview,file));$('file-preview-content').scrollTop=scroll;
    };
    cachedPreviewFile=async preview=>{
      const id='file_native'+crypto.randomUUID().replaceAll('-','');
      try {
        const value=await rpc('fast_file',{id,device:preview.deviceId,path:preview.path});
        if(value){
          if(!previewCurrent(preview)){rpc('close_file',{id}).catch(()=>{});return null;}
          handles.add(id);preview.nativeId=id;return entry(preview,decode(value));
        }
      }catch(error){
        // A local permission/read error must stay visible; never silently upload it.
        if(error.message.startsWith('本机')){preview.nativeError=error.message;return null;}
      }
      return cachedOriginal(preview);
    };
    showPreviewFile=(preview,item,cached)=>{
      showOriginal(preview,item,cached);
      if(previewCurrent(preview)&&preview.nativeId)$('file-preview-info').textContent=size(item.file.data.byteLength)+' · '+(item.file.route==='local'?'本机直读':'局域网直传');
    };
    persistPreviewFile=(preview,item)=>preview.nativeId?Promise.resolve():persistOriginal(preview,item);
    fetchFilePreview=async preview=>{
      if(preview.nativeError){
        if(preview.nativeErrorShown){
          delete preview.nativeError;
          const item=await cachedPreviewFile(preview);
          if(!previewCurrent(preview))return;
          if(item){showPreviewFile(preview,item);await renewFilePreviewWatch(preview);scheduleFilePreviewCheck(preview);$('retry-file-preview').hidden=true;return;}
          // Preserve the local route even if authorization/network state changed.
          if(!preview.nativeError)preview.nativeError='本机文件暂时无法读取，请重试';
        }
        preview.nativeErrorShown=true;
        $('file-preview-info').textContent='本机读取失败';$('file-preview-content').textContent=preview.nativeError;$('retry-file-preview').hidden=false;return;
      }
      if(preview.nativeId){try{await update(preview);}catch(error){$('file-preview-info').textContent=error.message;}return;}
      return fetchPreviewOriginal(preview);
    };
    supportsFilePreviewWatch=preview=>!!preview.nativeId||supportsOriginal(preview);
    renewFilePreviewWatch=async preview=>{
      if(!preview.nativeId)return renewOriginal(preview);
      preview.watchId=preview.nativeId;preview.watchExpiresAt=Date.now()+60000;
    };
    stopFilePreviewWatch=preview=>{
      if(!preview?.nativeId)return stopOriginal(preview);
      if(previewCurrent(preview))return; // Background tabs retain their native watch.
      handles.delete(preview.nativeId);rpc('close_file',{id:preview.nativeId}).catch(()=>{});delete preview.watchId;
    };
    openFileShare=async(id,name)=>{
      if(!nativeId(id))return shareOriginal(id,name);
      try{const value=await rpc('native_share',{id});shareOriginal(value.id,name);}catch(error){toast(error.message);}
    };
    listeners.add(async event=>{
      const preview=filePreview;if(!preview||preview.nativeId!==event.data?.id||!previewCurrent(preview))return;
      if(event.event==='fast_file')await update(preview).catch(()=>{});
      if(event.event==='fast_file_error'){
        if(preview.file?.route==='lan'){
          // Wi-Fi changed or the peer disappeared: retain bytes while restoring OSS.
          handles.delete(preview.nativeId);rpc('close_file',{id:preview.nativeId}).catch(()=>{});delete preview.nativeId;delete preview.watchId;
          preview.file={...preview.file,id:undefined};
          $('share-file-preview').disabled=true;$('open-file-preview').hidden=true;
          await fetchPreviewOriginal(preview);
        }else $('file-preview-info').textContent=event.data.error;
      }
    });
    return true;
  }
  function standalone(){
    const id=location.hash.slice(1);if(!/^\/file\/?$/.test(location.pathname)||!nativeId(id))return false;
    if(typeof load!=='function'||typeof download!=='function')return false;
    download=async(_grant,name)=>{try{const file=decode(await rpc('native_file',{id}));const url=URL.createObjectURL(new Blob([file.data]));const link=document.createElement('a');link.href=url;link.download=name;link.click();setTimeout(()=>URL.revokeObjectURL(url),1000);}catch(error){document.getElementById('share-status').textContent=error.message;}};
    listeners.add(async event=>{if(event.data?.id!==id)return;if(event.event==='fast_file'){const content=document.getElementById('shared-file-content'),scroll=content.scrollTop;await load();content.scrollTop=scroll;}if(event.event==='fast_file_error')document.getElementById('shared-file-info').textContent='连接中断，保留当前内容';});
    return true;
  }
  addEventListener('pagehide',()=>{for(const id of handles)rpc('close_file',{id}).catch(()=>{});handles.clear();});
  function ready(){serverSettings();if(!standalone()&&!install()){const timer=setInterval(()=>{if(install())clearInterval(timer);},50);setTimeout(()=>clearInterval(timer),10000);}}
  if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',ready,{once:true});else ready();
})();
