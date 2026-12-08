'use strict';
const content=document.getElementById('content');
const send=value=>window.ipc.postMessage(JSON.stringify(value));
function esc(value){return String(value).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));}
const md=window.markdownit({html:false,linkify:true,breaks:true}).disable('image');markdownMath(md);
const fence=md.renderer.rules.fence;
md.renderer.rules.fence=(tokens,index,options,env,self)=>tokens[index].info.trim().toLowerCase()==='mermaid'?`<div class="diagram" data-mermaid="${esc(tokens[index].content)}"></div>`:fence(tokens,index,options,env,self);
let state={},revision=0,requested=new Set(),images=new Map();
const sourceContext=()=>({device:state.device,base:state.base,path:state.path||null});
window.relayImage=(id,url)=>{images.set(id,url);for(const node of document.querySelectorAll('[data-image]'))if(node.dataset.image===id){node.src=url;node.classList.remove('image-loading');}};
function attachments(node,row){
 for(const file of row.files||[]){const card=document.createElement('span');card.className='attachment';card.innerHTML=`<a href="#" data-file="${esc(file.id)}">${esc(file.name)}</a> <button data-share="${esc(file.id)}">分享</button>`;node.append(card);}
 for(const img of row.images||[]){const image=document.createElement('img');image.dataset.image=img.id;image.alt=img.name;image.className='image-loading';image.dataset.file=img.id;if(images.has(img.id)){image.src=images.get(img.id);image.className='';}else if(!requested.has(img.id)){requested.add(img.id);send({type:'image',id:img.id});}node.append(image);}
}
window.relayUpdate=next=>{
 const atBottom=scrollY+innerHeight>=document.documentElement.scrollHeight-70,oldState=state;
 const anchor=[...content.querySelectorAll('article')].find(node=>node.getBoundingClientRect().bottom>0),anchorTop=anchor?.getBoundingClientRect().top;
 state=next;document.body.dataset.kind=next.kind;revision++;const generation=revision;
 if(next.kind==='conversation'){
  if(oldState.agent!==next.agent){content.replaceChildren();requested=new Set();images=new Map();}
  let more=document.getElementById('load-older');if(next.has_more&&!more){more=document.createElement('button');more.id='load-older';more.textContent='加载更早消息';content.prepend(more);}else if(!next.has_more&&more)more.remove();
  const existing=new Map([...content.querySelectorAll('article')].map(e=>[e.dataset.key,e]));let cursor=more?.nextSibling||content.firstChild;
  for(const row of next.rows){let node=existing.get(row.key);if(!node){node=document.createElement('article');node.dataset.key=row.key;}existing.delete(row.key);
   const signature=JSON.stringify(row);if(node.dataset.signature!==signature){node.dataset.signature=signature;node.className=row.role;node.replaceChildren();let head=document.createElement('header');head.textContent=row.role==='user'?'你':next.agent_kind==='claude'?'Claude':'Codex';node.append(head);let body=document.createElement('div');body.className='body';if(row.role==='user')body.textContent=row.text;else body.innerHTML=md.render(row.text||'');node.append(body);attachments(node,row);
    if(row.error){let e=document.createElement('p');e.className='error';e.textContent=row.error;node.append(e);}if(row.status==='running'||row.status==='cancelling'){let s=document.createElement('p');s.className='status';s.textContent='正在执行…';node.append(s);}if(row.diagnostics){let d=document.createElement('details'),s=document.createElement('summary'),p=document.createElement('pre');s.textContent='执行日志';p.textContent=row.diagnostics;d.append(s,p);node.append(d);}}
   if(node!==cursor)content.insertBefore(node,cursor);cursor=node.nextSibling;
  }
  for(const node of existing.values())node.remove();
  enhance(content,generation);
  requestAnimationFrame(()=>{if(oldState.agent!==next.agent||atBottom)scrollTo(0,document.documentElement.scrollHeight);else if(anchor?.isConnected)scrollBy(0,anchor.getBoundingClientRect().top-anchorTop);});
 }else{
  const signature=JSON.stringify(next);if(content.dataset.signature===signature)return;content.dataset.signature=signature;content.replaceChildren();
  if(next.kind==='html'){
    const frame=document.createElement('iframe');frame.className='html-frame';frame.sandbox='allow-scripts';frame.referrerPolicy='no-referrer';
    frame.srcdoc=`<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'none'; form-action 'none'; base-uri 'none'">${next.text}`;
    content.append(frame);
  }else if(next.kind==='markdown'){content.innerHTML=md.render(next.text||'');enhance(content,generation);}
  else{let pre=document.createElement('pre');pre.className='file-source';const lines=(next.text||'').split('\n');lines.forEach((s,i)=>{let row=document.createElement('div');if(i+1===next.line)row.className='target';row.textContent=s||' ';pre.append(row)});content.append(pre);content.querySelector('.target')?.scrollIntoView({block:'center'});}
 }
};
function enhance(root,generation){
 renderMath(root);
 for(const pre of root.querySelectorAll('pre')){if(pre.querySelector('button'))continue;let button=document.createElement('button');button.textContent='复制';button.onclick=()=>send({type:'copy',text:pre.querySelector('code')?.textContent||pre.textContent});pre.append(button);}
 for(const node of root.querySelectorAll('[data-mermaid]')){const source=node.dataset.mermaid;delete node.dataset.mermaid;drawDiagram(node,source,generation);}
}
let mermaidPromise,diagramId=0;
async function drawDiagram(node,source,generation){
 try{
  if(source.length>40000)throw Error('流程图内容过长');
  mermaidPromise??=import('relay://localhost/vendor/mermaid-12.3.0/mermaid.esm.min.mjs').then(m=>{m.default.initialize({startOnLoad:false,securityLevel:'strict',theme:'neutral',maxTextSize:40000});return m.default;});
  const mermaid=await mermaidPromise,{svg}=await mermaid.render('diagram_'+(++diagramId),source);
  if(!node.isConnected)return;node.innerHTML='<div class="diagram-toolbar"><button data-zoom="in">＋</button><button data-zoom="out">－</button><button data-zoom="fit">适应</button><button data-zoom="full">全屏</button></div><div class="diagram-viewport"><div class="diagram-canvas"></div></div>';
  const viewport=node.querySelector('.diagram-viewport'),canvas=node.querySelector('.diagram-canvas');canvas.innerHTML=svg;
  const element=canvas.querySelector('svg');element.style.maxWidth='none';const box=element.viewBox.baseVal;const width=box.width||800,height=box.height||400;element.setAttribute('width',width);element.setAttribute('height',height);
  let scale=1,x=0,y=0,drag=null;const apply=()=>canvas.style.transform=`translate(${x}px,${y}px) scale(${scale})`;
  const fit=()=>{scale=Math.min((viewport.clientWidth-24)/width,(viewport.clientHeight-24)/height,1.5);x=(viewport.clientWidth-width*scale)/2;y=(viewport.clientHeight-height*scale)/2;apply();};
  const zoom=(factor,cx=viewport.clientWidth/2,cy=viewport.clientHeight/2)=>{const next=Math.min(6,Math.max(.1,scale*factor));x=cx-(cx-x)*next/scale;y=cy-(cy-y)*next/scale;scale=next;apply();};
  viewport.onwheel=e=>{e.preventDefault();const r=viewport.getBoundingClientRect();zoom(e.deltaY<0?1.1:1/1.1,e.clientX-r.left,e.clientY-r.top);};
  viewport.onpointerdown=e=>{drag={x:e.clientX,y:e.clientY,ox:x,oy:y};viewport.setPointerCapture(e.pointerId);};viewport.onpointermove=e=>{if(drag){x=drag.ox+e.clientX-drag.x;y=drag.oy+e.clientY-drag.y;apply();}};viewport.onpointerup=()=>drag=null;viewport.ondblclick=fit;
  node.querySelectorAll('[data-zoom]').forEach(b=>b.onclick=()=>{const type=b.dataset.zoom;if(type==='in')zoom(1.2);else if(type==='out')zoom(1/1.2);else if(type==='fit')fit();else node.requestFullscreen?.();});new ResizeObserver(fit).observe(viewport);fit();
 }catch(error){node.textContent='流程图无法渲染：'+error.message;}
}
content.addEventListener('click',event=>{
 const target=event.target.closest('[data-file],[data-share],a,#load-older');if(!target)return;
 if(target.id==='load-older'){send({type:'older'});return;}
 if(target.dataset.share){event.preventDefault();send({type:'share',id:target.dataset.share});return;}
 if(target.dataset.file){event.preventDefault();send({type:'attachment',id:target.dataset.file});return;}
 if(target.tagName==='A'){event.preventDefault();send({type:'link',href:target.getAttribute('href'),...sourceContext()});}
});
send({type:'ready'});
