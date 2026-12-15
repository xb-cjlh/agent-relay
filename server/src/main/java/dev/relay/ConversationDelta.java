package dev.relay;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.*;
import java.util.*;

/** A connection keeps its own message IDs; array position is never a message identity. */
final class ConversationDelta {
    private static final JsonNodeFactory JSON=JsonNodeFactory.instance;
    static Map<String,JsonNode> messages(JsonNode snapshot) {
        Map<String,JsonNode> result=new LinkedHashMap<>();
        snapshot.path("messages").forEach(message->result.put(message.path("id").asText(),message));
        return result;
    }
    static ObjectNode recent(JsonNode full) {
        ObjectNode result=((ObjectNode)full).deepCopy();
        ArrayNode messages=result.putArray("messages");
        JsonNode source=full.path("messages");
        for(int i=Math.max(0,source.size()-100);i<source.size();i++)messages.add(source.get(i));
        // IDs let a reconnect retract deleted messages without resending old bodies.
        ArrayNode ids=result.putArray("message_ids");
        source.forEach(message->ids.add(message.path("id").asText()));
        result.put("has_more",source.size()>100);
        result.set("message_versions",CacheSync.messageVersions(messages));
        return result;
    }
    static ObjectNode between(JsonNode before,JsonNode after) {
        var oldMessages=messages(before);var newMessages=messages(after);
        Set<String> recentIds=new HashSet<>();
        var previous=before.path("messages");
        for(int i=Math.max(0,previous.size()-100);i<previous.size();i++)recentIds.add(previous.get(i).path("id").asText());
        ObjectNode result=JSON.objectNode();
        ArrayNode added=result.putArray("messages"),patches=result.putArray("patches"),removed=result.putArray("removed_ids");
        newMessages.forEach((id,message)->{
            JsonNode old=oldMessages.get(id);
            // Newly connected clients only have the last page as a patch baseline.
            if(old==null||(!old.equals(message)&&!recentIds.contains(id)))added.add(message);
            else if(!old.equals(message)) {
                ObjectNode patch=patches.addObject().put("id",id);
                diff(old,message,List.of(),patch.putArray("ops"));
            }
        });
        oldMessages.keySet().stream().filter(id->!newMessages.containsKey(id)).forEach(removed::add);
        // Also remove any pre-upgrade duplicates held in a browser's history cache.
        Set<String> suppressed=new HashSet<>();before.path("suppressed_message_ids").forEach(id->suppressed.add(id.asText()));
        after.path("suppressed_message_ids").forEach(id->{if(!suppressed.contains(id.asText())&&!oldMessages.containsKey(id.asText()))removed.add(id);});
        ObjectNode metadata=result.putObject("metadata");
        for(String key:List.of("agent","active_jobs","approvals","tool_activity"))
            if(!Objects.equals(before.get(key),after.get(key)))metadata.set(key,after.path(key));
        if(added.isEmpty()&&patches.isEmpty()&&removed.isEmpty()&&metadata.isEmpty())return null;
        ObjectNode versions=result.putObject("message_versions");
        newMessages.forEach((id,message)->{if(!message.equals(oldMessages.get(id)))versions.put(id,CacheSync.revision(message));});
        return result;
    }
    private static List<Object> child(List<Object> path,Object key) {
        var next=new ArrayList<>(path);next.add(key);return next;
    }
    private static ObjectNode op(ArrayNode ops,String type,List<Object> path) {
        ObjectNode op=ops.addObject().put("op",type);ArrayNode target=op.putArray("path");
        for(Object key:path) {if(key instanceof Integer index)target.add(index);else target.add((String)key);}
        return op;
    }
    static void diff(JsonNode before,JsonNode after,List<Object> path,ArrayNode ops) {
        if(before.equals(after))return;
        if(before.isObject()&&after.isObject()) {
            before.fieldNames().forEachRemaining(key->{if(!after.has(key))op(ops,"remove",child(path,key));});
            after.fields().forEachRemaining(field->{
                var next=child(path,field.getKey());
                if(!before.has(field.getKey()))op(ops,"set",next).set("value",field.getValue());
                else diff(before.get(field.getKey()),field.getValue(),next,ops);
            });
        } else if(before.isArray()&&after.isArray()) {
            for(int i=0;i<Math.min(before.size(),after.size());i++)diff(before.get(i),after.get(i),child(path,i),ops);
            for(int i=before.size()-1;i>=after.size();i--)op(ops,"remove",child(path,i));
            for(int i=before.size();i<after.size();i++)op(ops,"set",child(path,i)).set("value",after.get(i));
        } else if(before.isTextual()&&after.isTextual()&&after.textValue().startsWith(before.textValue())) {
            // Java and JavaScript both count UTF-16 units, including emoji pairs.
            op(ops,"append",path).put("offset",before.textValue().length()).put("value",after.textValue().substring(before.textValue().length()));
        } else op(ops,"set",path).set("value",after);
    }
}
