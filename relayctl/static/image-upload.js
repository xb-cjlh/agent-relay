/* Attachments go directly to OSS. Raster images keep the compressed image path. */
window.RelayImages = (() => {
  const targetBytes = 1024 * 1024, maxEdge = 2048;
  const encode = (canvas,type,quality) => new Promise((resolve,reject) => canvas.toBlob(blob => blob ? resolve(blob) : reject(new Error('无法压缩图片')),type,quality));
  function check(signal) { if (signal?.aborted) throw new DOMException('已取消图片上传','AbortError'); }
  async function decode(file) {
    if (typeof createImageBitmap === 'function') {
      try { return await createImageBitmap(file); } catch {}
    }
    const url = URL.createObjectURL(file), image = new Image();
    try {
      image.src = url; await image.decode();
      return {width:image.naturalWidth,height:image.naturalHeight,image,close:()=>URL.revokeObjectURL(url)};
    } catch { URL.revokeObjectURL(url); throw new Error('浏览器无法读取这张图片，请转换为 PNG 或 JPEG'); }
  }
  async function prepare(file,signal) {
    check(signal);
    if (!file.size || file.size > 30*1024*1024) throw new Error('原始图片最大 30 MiB，请缩小后上传');
    const bitmap = await decode(file);
    let blob, width, height;
    try {
      check(signal);
      if (!bitmap.width || !bitmap.height || bitmap.width*bitmap.height > 100000000) throw new Error('图片分辨率过大，请先缩小图片');
      const scale = Math.min(1,maxEdge/Math.max(bitmap.width,bitmap.height));
      width = Math.max(1,Math.round(bitmap.width*scale)); height = Math.max(1,Math.round(bitmap.height*scale));
      if (scale===1 && ((file.type==='image/png' && file.size<=targetBytes) || (file.type==='image/jpeg' && file.size<=256*1024))) {
        blob = file;
      } else {
        const canvas = document.createElement('canvas'); canvas.width=width; canvas.height=height;
        const context = canvas.getContext('2d');
        context.drawImage(bitmap.image||bitmap,0,0,width,height);
        if (file.type==='image/png') {
          const png = await encode(canvas,'image/png');
          if (png.size<=targetBytes) blob=png;
        }
        if (!blob) {
          // Flatten transparency on white before converting to JPEG.
          context.globalCompositeOperation='destination-over'; context.fillStyle='#fff'; context.fillRect(0,0,width,height);
          for (const quality of [0.84,0.74,0.64]) {
            check(signal); blob=await encode(canvas,'image/jpeg',quality);
            if (blob.size<=targetBytes) break;
          }
          while (blob.size>targetBytes && Math.max(width,height)>512) {
            check(signal);
            width=Math.max(1,Math.round(width*0.8)); height=Math.max(1,Math.round(height*0.8));
            const smaller=document.createElement('canvas');smaller.width=width;smaller.height=height;
            smaller.getContext('2d').drawImage(canvas,0,0,width,height);
            blob=await encode(smaller,'image/jpeg',0.74);
            canvas.width=width;canvas.height=height;canvas.getContext('2d').drawImage(smaller,0,0);
          }
        }
      }
    } finally { bitmap.close(); }
    check(signal);
    if (blob.size>targetBytes) throw new Error('压缩后的图片仍然过大，请裁剪后再上传');
    const buffer=await blob.arrayBuffer();
    const sha256=[...new Uint8Array(await crypto.subtle.digest('SHA-256',buffer))].map(n=>n.toString(16).padStart(2,'0')).join('');
    const md5=btoa(SparkMD5.ArrayBuffer.hash(buffer,true));
    const suffix=blob.type==='image/png'?'.png':'.jpg';
    const name=(file.name||'粘贴的图片').replace(/\.[^.]+$/,'').slice(0,245)+suffix;
    return {blob,name,mime:blob.type,size:blob.size,sha256,md5,width,height};
  }
  const isImage = file => /^image\/(png|jpeg|webp|gif|heic|heif|avif|bmp)$/i.test(file.type);
  const maxFileBytes=1024*1024*1024, maxTotalBytes=2*maxFileBytes;
  function hashFile(file,signal,onProgress) {
    return new Promise((resolve,reject) => {
      const worker=new Worker('/file-hash-worker.js');
      const finish=(error,value) => {worker.terminate();signal?.removeEventListener('abort',cancel);error?reject(error):resolve(value);};
      const cancel=()=>finish(new DOMException('已取消附件上传','AbortError'));
      signal?.addEventListener('abort',cancel,{once:true});
      worker.onmessage=({data})=>{
        if(data.error)finish(new Error(data.error));
        else if(data.sha256)finish(null,data);
        else onProgress?.(data.progress);
      };
      worker.onerror=()=>finish(new Error('文件校验失败，请重新选择'));
      worker.postMessage(file);
      if(signal?.aborted)cancel();
    });
  }
  async function prepareFile(file,signal,onProgress) {
    check(signal);
    if (file.size>maxFileBytes) throw new Error('单个文件最大 1 GiB');
    const {sha256,md5}=await hashFile(file,signal,onProgress);
    check(signal);
    return {blob:file,name:file.name||'attachment',mime:'application/octet-stream',size:file.size,sha256,md5};
  }
  function directUpload(ticket,blob,signal,onProgress) {
    return new Promise((resolve,reject)=>{
      const xhr=new XMLHttpRequest();
      const cancel=()=>xhr.abort();
      const done=(error)=>{signal?.removeEventListener('abort',cancel);error?reject(error):resolve();};
      xhr.open('PUT',ticket.url);xhr.timeout=2*60*60*1000;xhr.withCredentials=false;
      for(const [key,value] of Object.entries(ticket.headers))xhr.setRequestHeader(key,value);
      xhr.upload.onprogress=event=>{if(event.lengthComputable)onProgress?.(event.loaded/event.total);};
      xhr.onload=()=>done(xhr.status>=200&&xhr.status<300?null:new Error(`附件直传失败 (${xhr.status})`));
      xhr.onerror=()=>done(new Error('附件直传失败，请检查网络后重试'));
      xhr.ontimeout=()=>done(new Error('附件上传超时，请重试'));
      xhr.onabort=()=>done(new DOMException('已取消附件上传','AbortError'));
      signal?.addEventListener('abort',cancel,{once:true});
      xhr.send(blob);if(signal?.aborted)cancel();
    });
  }
  async function upload(prepared,api,signal,resource='images',onProgress) {
    check(signal);
    const {blob,name,mime,size,sha256,md5}=prepared;
    const ticket=await api(resource+'/uploads',{name,mime,size,sha256,md5});
    check(signal);
    let putError;
    try {
      await directUpload(ticket,blob,signal,onProgress);
    } catch(error) { putError=error; }
    check(signal);
    // Confirm even after a lost PUT response. Completion is idempotent.
    for (let attempt=0;attempt<2;attempt++) {
      try { return await api(resource+'/uploads/'+encodeURIComponent(ticket.uploadId)+'/complete',{}); }
      catch(error) {
        if (!attempt && (!error.status || error.status>=500)) {check(signal);continue;}
        if (putError && error.status===409) throw new Error('附件直传失败，请检查网络后重新选择');
        throw error;
      }
    }
  }
  return {prepare,prepareFile,isImage,upload,maxFileBytes,maxTotalBytes};
})();
