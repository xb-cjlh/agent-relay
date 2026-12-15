package dev.relay;

import java.nio.charset.StandardCharsets;
import java.util.*;
import static dev.relay.Values.*;

/** Bounded activity snapshots, kept outside chat messages and public shares. */
final class ToolActivity {
    private final Store store;
    ToolActivity(Store store) { this.store=store; }

    private String field(Map<String,Object> entry,String key,int limit) {
        String value=text(entry.getOrDefault(key,""));
        if(value.indexOf('\0')>=0||value.codePointCount(0,value.length())>limit)throw new ApiException("工具记录字段过长或无效: "+key);
        return value;
    }
    void record(String agent,String source,Object value) {
        var entries=new ArrayList<Map<String,Object>>();
        var ids=new HashSet<String>();
        for(Object raw:list(value,60)) {
            var entry=object(raw);
            String id=required(entry,"id",200),name=required(entry,"name",120),status=required(entry,"status",20);
            if(!ids.add(id)||!Set.of("running","succeeded","failed","cancelled").contains(status))throw new ApiException("工具记录状态或 ID 无效");
            double started=number(entry.get("started_at")),updated=number(entry.get("updated_at"));
            if(started<0||updated<0)throw new ApiException("工具记录时间无效");
            entries.add(map("id",id,"name",name,"input",field(entry,"input",1500),"output",field(entry,"output",4000),"status",status,"started_at",started,"updated_at",updated));
        }
        String encoded=store.encode(entries);
        if(encoded.getBytes(StandardCharsets.UTF_8).length>64000)throw new ApiException("工具记录过大");
        store.update("INSERT INTO tool_activity(source_id,agent_id,entries,updated_at) VALUES(?,?,?,?) ON DUPLICATE KEY UPDATE updated_at=IF(entries<>VALUES(entries),VALUES(updated_at),updated_at),entries=VALUES(entries)",source,agent,encoded,now());
    }
    List<Map<String,Object>> recent(String agent) {
        var result=new LinkedHashMap<String,Map<String,Object>>();
        var rows=store.rows("SELECT entries FROM tool_activity WHERE agent_id=? OR agent_id IN (SELECT id FROM agents WHERE merged_into=?) ORDER BY updated_at DESC LIMIT 20",agent,agent);
        for(var row:rows)for(Object raw:list(store.decode(row.get("entries")),60)) {
            var entry=object(raw);String id=text(entry.get("id"));var old=result.get(id);
            if(old==null || number(entry.get("updated_at"))>number(old.get("updated_at"))) {
                if(old!=null && !"running".equals(old.get("status")) && "running".equals(entry.get("status")))continue;
                result.put(id,entry);
            }
        }
        var entries=new ArrayList<>(result.values());
        entries.sort(Comparator.<Map<String,Object>>comparingDouble(e->number(e.get("started_at"))).thenComparing(e->text(e.get("id"))));
        while(entries.size()>60 || (!entries.isEmpty()&&store.encode(entries).getBytes(StandardCharsets.UTF_8).length>64000))entries.remove(0);
        return entries;
    }
}
