'use strict';
importScripts('/vendor/js-sha256-0.11.1.min.js','/vendor/spark-md5.min.js');
self.onmessage = async event => {
  try {
    const file=event.data, sha=sha256.create(), md5=new SparkMD5.ArrayBuffer();
    const chunkSize=4*1024*1024;
    for(let offset=0;offset<file.size;offset+=chunkSize) {
      const buffer=await file.slice(offset,offset+chunkSize).arrayBuffer();
      sha.update(buffer);md5.append(buffer);
      self.postMessage({progress:Math.min(file.size,offset+chunkSize)/file.size});
    }
    self.postMessage({sha256:sha.hex(),md5:btoa(md5.end(true))});
  } catch { self.postMessage({error:'文件校验失败，请重新选择'}); }
};
