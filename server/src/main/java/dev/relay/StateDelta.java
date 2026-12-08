package dev.relay;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.*;
import java.util.*;

/** Stable entity IDs make list reordering independent of field patches. */
final class StateDelta {
    private static final JsonNodeFactory JSON=JsonNodeFactory.instance;
    static final List<String> COLLECTIONS=List.of("devices","agents","jobs","artifacts","directories");

    static ObjectNode normalize(JsonNode value) {
        ObjectNode result=value.deepCopy();
        result.remove("server_time");
        // Last-seen changes on every heartbeat; the derived online flag is sufficient.
        result.path("devices").forEach(device->((ObjectNode)device).remove("last_seen"));
        result.path("jobs").forEach(job->((ObjectNode)job).remove("lease_until"));
        return result;
    }
    static String key(String collection,JsonNode entity) {
        return collection.equals("directories") ? JSON.arrayNode().add(entity.path("device_id").asText()).add(entity.path("cwd").asText()).toString()
            : entity.path("id").asText();
    }
    private static Map<String,JsonNode> index(String collection,JsonNode values) {
        Map<String,JsonNode> result=new LinkedHashMap<>();
        values.forEach(value->result.put(key(collection,value),value));
        return result;
    }
    static ObjectNode between(JsonNode before,JsonNode after) {
        ObjectNode result=JSON.objectNode(),collections=result.putObject("collections");
        ObjectNode oldMetadata=((ObjectNode)before).deepCopy(),newMetadata=((ObjectNode)after).deepCopy();
        for(String name:COLLECTIONS) {
            var old=index(name,before.path(name));var next=index(name,after.path(name));
            ObjectNode changes=JSON.objectNode();
            ArrayNode added=changes.putArray("added"),patches=changes.putArray("patches"),removed=changes.putArray("removed_ids");
            next.forEach((id,value)->{
                if(!old.containsKey(id))added.add(value);
                else if(!old.get(id).equals(value)) {
                    var patch=patches.addObject().put("id",id);
                    ConversationDelta.diff(old.get(id),value,List.of(),patch.putArray("ops"));
                }
            });
            old.keySet().stream().filter(id->!next.containsKey(id)).forEach(removed::add);
            boolean reordered=!new ArrayList<>(old.keySet()).equals(new ArrayList<>(next.keySet()));
            if(reordered) {var order=changes.putArray("order");next.keySet().forEach(order::add);}
            if(!added.isEmpty()||!patches.isEmpty()||!removed.isEmpty()||reordered)collections.set(name,changes);
            oldMetadata.remove(name);newMetadata.remove(name);
        }
        ArrayNode ops=result.putArray("ops");
        ConversationDelta.diff(oldMetadata,newMetadata,List.of(),ops);
        if(collections.isEmpty()&&ops.isEmpty())return null;
        ObjectNode versions=result.putObject("cache_revisions");
        for(String name:COLLECTIONS) {
            ObjectNode changed=versions.putObject(name);
            var old=index(name,before.path(name));
            after.path(name).forEach(row->{String id=key(name,row);if(!row.equals(old.get(id)))changed.put(id,CacheSync.revision(row));});
        }
        ObjectNode meta=versions.putObject("metadata");
        newMetadata.fields().forEachRemaining(e->{if(!e.getValue().equals(oldMetadata.get(e.getKey())))meta.put(e.getKey(),CacheSync.revision(e.getValue()));});
        return result;
    }
}
