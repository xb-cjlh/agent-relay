'use strict';
// This closure survives document.write without exposing its state to file scripts.
(() => {
  const morph=Idiomorph.morph,send=parent.postMessage.bind(parent),raf=requestAnimationFrame.bind(window);
  let initialized=false,scripts='',source='',reloading=false,activation=null;
  function reference(node) {
    if(!node)return null;
    if(node.nodeType===1&&node.id&&document.getElementById(node.id)===node)return {id:node.id};
    const path=[];
    while(node&&node!==document.documentElement){const p=node.parentNode;if(!p)return null;path.unshift([...p.childNodes].indexOf(node));node=p;}
    return node?{path}:null;
  }
  function resolve(ref) {
    if(!ref)return null;
    if(ref.id)return document.getElementById(ref.id);
    return ref.path?.reduce((node,index)=>node?.childNodes[index],document.documentElement)||null;
  }
  function capture() {
    const controls=[...document.querySelectorAll('input,textarea,select')].filter(e=>e.type!=='file').filter(e=>
      e===document.activeElement||(e.tagName==='SELECT'?[...e.options].some(o=>o.selected!==o.defaultSelected):e.value!==e.defaultValue||e.checked!==e.defaultChecked)
    ).map(e=>({ref:reference(e),value:e.value,checked:e.checked,indeterminate:e.indeterminate,selected:e.tagName==='SELECT'?[...e.options].map(o=>o.selected):null,start:e.selectionStart,end:e.selectionEnd,direction:e.selectionDirection}));
    const scroll=[...document.querySelectorAll('*')].filter(e=>e.scrollTop||e.scrollLeft).map(e=>({ref:reference(e),x:e.scrollLeft,y:e.scrollTop}));
    const details=[...document.querySelectorAll('details')].map(e=>({ref:reference(e),open:e.open}));
    const selection=getSelection(),range=selection?.rangeCount?selection.getRangeAt(0):null;
    return {x:scrollX,y:scrollY,controls,scroll,details,focus:reference(document.activeElement),
      selection:range&&!range.collapsed?{start:reference(range.startContainer),startOffset:range.startOffset,end:reference(range.endContainer),endOffset:range.endOffset,text:range.toString()}:null};
  }
  function restore(view,focus=false) {
    if(!view)return;
    for(const item of view.controls||[]) {
      const e=resolve(item.ref);if(!e||e.type==='file')continue;
      if(e.tagName==='SELECT'&&item.selected)[...e.options].forEach((o,i)=>o.selected=!!item.selected[i]);
      else if('value' in e)e.value=item.value;
      if('checked' in e){e.checked=item.checked;e.indeterminate=item.indeterminate;}
      if(item.start!=null)try{e.setSelectionRange(item.start,item.end,item.direction);}catch{}
    }
    for(const item of view.details||[]){const e=resolve(item.ref);if(e?.tagName==='DETAILS')e.open=item.open;}
    if(focus)resolve(view.focus)?.focus?.({preventScroll:true});
    if(view.selection)try{
      const saved=view.selection,start=resolve(saved.start),end=resolve(saved.end),range=document.createRange();
      if(start&&end){range.setStart(start,saved.startOffset);range.setEnd(end,saved.endOffset);if(range.toString()===saved.text){const selection=getSelection();selection.removeAllRanges();selection.addRange(range);}}
    }catch{}
    for(const item of view.scroll||[]){const e=resolve(item.ref);if(e){e.scrollLeft=item.x;e.scrollTop=item.y;}}
    scrollTo(view.x,view.y);
  }
  function receive(event) {
    if(event.source!==parent)return;
    const data=event.data;
    if(data?.type==='relay-capture-html') {send({type:'relay-html-state',request:data.request,view:capture()},'*');return;}
    if(data?.type==='relay-restore-html') {
      activation=data.view;restore(activation);
      raf(()=>{restore(activation);send({type:'relay-html-restored',request:data.request},'*');});return;
    }
    if(data?.type==='relay-activate-html'){
      const view=activation;
      // Restore after reveal; browsers may restrict focus in a fresh sandbox.
      raf(()=>{restore(view,!!data.focus);if(activation===view)activation=null;});return;
    }
    if(data?.type!=='relay-render-html'||typeof data.html!=='string'||reloading)return;
    const html=data.html;
    if(initialized&&source===html)return;
    const next=new DOMParser().parseFromString(html,'text/html');
    const nextScripts=JSON.stringify([...next.scripts].map(script=>[...script.attributes].map(a=>[a.name,a.value]).concat([script.textContent])));
    // New code gets a fresh runtime, prepared alongside the still-visible frame.
    if(initialized&&scripts!==nextScripts){reloading=true;send({type:'relay-html-reload'},'*');return;}
    if(!initialized) {
      initialized=true;scripts=nextScripts;source=html;
      document.open();
      window.addEventListener('message',receive);
      window.addEventListener('load',()=>raf(()=>send({type:'relay-html-rendered'},'*')),{once:true});
      document.write(html);document.close();
      return;
    }
    const view=capture();source=html;
    morph(document.documentElement,next.documentElement,{
      ignoreActiveValue:true,
      callbacks:{
        beforeNodeMorphed:(old,node)=>!old.isEqualNode(node),
        beforeAttributeUpdated:(name,node)=>!(name==='open'&&node.tagName==='DETAILS'),
      },
    });
    restore(view);
  }
  window.addEventListener('message',receive);
  send({type:'relay-html-ready'},'*');
})();
