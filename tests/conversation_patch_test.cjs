const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const context = {window:{},structuredClone};
vm.runInNewContext(fs.readFileSync('relayctl/static/conversation-stream.js','utf8'),context);
const patch = context.window.RelayConversationStream.patch;
const before = {id:'one',content:'你好🙂',status:'running',segments:[{content:'你好🙂'}]};
const after = patch(before,[
  {op:'append',path:['content'],offset:4,value:' again'},
  {op:'append',path:['segments',0,'content'],offset:4,value:' again'},
  {op:'set',path:['segments',1],value:{content:'second'}},
  {op:'set',path:['status'],value:'succeeded'}
]);
assert.equal(after.content,'你好🙂 again');
assert.equal(after.segments[0].content,after.content);
assert.equal(after.segments[1].content,'second');
assert.equal(before.content,'你好🙂');
assert.throws(()=>patch(before,[{op:'append',path:['content'],offset:3,value:'bad'}]),/Stale/);
assert.throws(()=>patch(before,[{op:'set',path:['__proto__','polluted'],value:true}]),/Invalid/);
assert.equal({}.polluted,undefined);
const corrected = patch(after,[{op:'set',path:['content'],value:'rewritten'},{op:'remove',path:['segments',1]}]);
assert.equal(corrected.content,'rewritten');assert.equal(corrected.segments.length,1);
console.log('conversation patch: append, emoji, correction, removal, stale offsets passed');
