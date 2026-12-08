'use strict';

function previewText(data,limit=256*1024,maxLines=5000) {
  const bytes = new Uint8Array(data), slice = bytes.subarray(0,limit);
  const encoding = bytes[0] === 0xff && bytes[1] === 0xfe ? 'utf-16le' : bytes[0] === 0xfe && bytes[1] === 0xff ? 'utf-16be' : 'utf-8';
  let text;
  try { text = new TextDecoder(encoding,{fatal:true}).decode(slice,{stream:bytes.length > limit}); }
  catch { return null; }
  if (/[\u0000-\u0008\u000b\u000e-\u001f]/.test(text)) return null;
  const lines = text.replace(/\r\n?/g,'\n').split('\n');
  const truncated = bytes.length > limit || lines.length > maxLines;
  return {text:lines.slice(0,maxLines).join('\n'),truncated};
}

// Shared by the conversation pane and standalone file windows.
function patchFilePreview(container,next) {
  const top=container.scrollTop,left=container.scrollLeft;
  Idiomorph.morph(container,[...next.childNodes],{morphStyle:'innerHTML',ignoreActiveValue:true,callbacks:{
    beforeNodeMorphed:(old,node)=>{
      if(old.matches?.('[data-mermaid]')&&node.matches?.('[data-mermaid]')&&old.querySelector('code')?.textContent===node.querySelector('code')?.textContent)return false;
      return !old.isEqualNode(node);
    },
    beforeAttributeUpdated:(name,node)=>!(name==='open'&&node.tagName==='DETAILS'),
  }});
  container.scrollTop=top;container.scrollLeft=left;
}

const htmlPreviewStates=new WeakMap();let htmlReplacementSequence=0;
function prepareHtmlReplacement(frame,state) {
  state.replacement?.remove();
  const next=frame.cloneNode(false),rect=frame.getBoundingClientRect();
  next.className='html-file-pending';next.setAttribute('aria-hidden','true');next.inert=true;next.tabIndex=-1;
  Object.assign(next.style,{position:'fixed',left:'0',top:'0',width:rect.width+'px',height:rect.height+'px',border:'0',opacity:'0',pointerEvents:'none'});
  htmlPreviewStates.set(next,{html:state.html,ready:false,previous:frame,request:++htmlReplacementSequence});
  state.replacement=next;frame.after(next);
}
window.addEventListener('message',event=>{
  const data=event.data;
  if(!['relay-html-ready','relay-html-reload','relay-html-rendered','relay-html-state','relay-html-restored'].includes(data?.type))return;
  const frame=[...document.querySelectorAll('iframe[data-html-preview]')].find(frame=>frame.contentWindow===event.source);
  const state=frame&&htmlPreviewStates.get(frame);if(!state)return;
  if(data.type==='relay-html-ready'){state.ready=true;frame.contentWindow.postMessage({type:'relay-render-html',html:state.html},'*');return;}
  if(data.type==='relay-html-reload'){if(!state.previous)prepareHtmlReplacement(frame,state);return;}
  if(data.type==='relay-html-rendered'){
    if(state.previous?.isConnected&&htmlPreviewStates.get(state.previous)?.replacement===frame)
      state.previous.contentWindow.postMessage({type:'relay-capture-html',request:state.request},'*');
    return;
  }
  if(data.type==='relay-html-state'){
    const next=state.replacement,replacement=next&&htmlPreviewStates.get(next);
    if(next?.isConnected&&data.request===replacement?.request)next.contentWindow.postMessage({type:'relay-restore-html',request:data.request,view:data.view},'*');
    return;
  }
  if(data.type==='relay-html-restored'){
    const old=state.previous,previous=old&&htmlPreviewStates.get(old);
    if(!old?.isConnected||previous?.replacement!==frame||data.request!==state.request)return;
    const container=old.parentElement,top=container.scrollTop,left=container.scrollLeft,x=scrollX,y=scrollY,focused=document.activeElement===old;
    frame.className=old.className;frame.removeAttribute('style');frame.removeAttribute('aria-hidden');frame.removeAttribute('tabindex');frame.inert=false;
    // Moving an iframe reloads its browsing context in Safari. Leave the ready
    // sibling where it was initialized and remove only the previous frame.
    state.previous=null;previous.replacement=null;old.remove();
    container.scrollTop=top;container.scrollLeft=left;scrollTo(x,y);
    if(focused)frame.focus({preventScroll:true});
    frame.contentWindow.postMessage({type:'relay-activate-html',focus:focused},'*');
  }
});
function renderHtmlFile(container,file) {
  if(!/\.html?$/i.test(file.name))return false;
  const source=previewText(file.data,16*1024*1024,Infinity);
  if(!source)return false;
  const existing=container.querySelector(':scope > iframe.html-file-frame');
  const previous=existing&&htmlPreviewStates.get(existing);
  if(previous) {
    existing.title=file.name+' · HTML 预览';
    if(previous.html!==source.text) {
      previous.html=source.text;
      if(previous.replacement)prepareHtmlReplacement(existing,previous);
      else if(previous.ready)existing.contentWindow?.postMessage({type:'relay-render-html',html:previous.html},'*');
    }
    return true;
  }
  const frame=document.createElement('iframe');frame.className='html-file-frame';frame.title=file.name+' · HTML 预览';
  frame.dataset.htmlPreview='';
  const state={html:source.text,ready:false};htmlPreviewStates.set(frame,state);
  frame.setAttribute('sandbox','allow-scripts');frame.setAttribute('referrerpolicy','no-referrer');
  frame.src='/html-preview.html';container.replaceChildren(frame);return true;
}
