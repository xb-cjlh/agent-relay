package dev.relay;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.*;
import java.util.*;
import static dev.relay.Values.hash;

/** Hashes are server-issued cache validators, never an authorization mechanism. */
final class CacheSync {
    private static final JsonNodeFactory JSON=JsonNodeFactory.instance;
    static String revision(JsonNode value) {return hash(value.toString());}
    static ObjectNode messageVersions(JsonNode messages) {
        ObjectNode versions=JSON.objectNode();messages.forEach(m->versions.put(m.path("id").asText(),revision(m)));return versions;
    }
    static ObjectNode page(JsonNode value) {
        ObjectNode result=value.deepCopy();result.set("message_versions",messageVersions(result.path("messages")));return result;
    }
    static ObjectNode conversation(JsonNode full,JsonNode known) {
        ObjectNode result=ConversationDelta.recent(full);
        Map<String,JsonNode> messages=ConversationDelta.messages(full);
        Set<String> targets=new LinkedHashSet<>();result.path("messages").forEach(m->targets.add(m.path("id").asText()));
        known.fieldNames().forEachRemaining(id->{if(messages.containsKey(id))targets.add(id);});
        ArrayNode changed=result.putArray("messages"),removed=result.putArray("removed_ids");
        ObjectNode versions=result.putObject("message_versions");
        for(String id:targets) {
            JsonNode message=messages.get(id);String version=revision(message);versions.put(id,version);
            if(!version.equals(known.path(id).asText()))changed.add(message);
        }
        known.fieldNames().forEachRemaining(id->{if(!messages.containsKey(id))removed.add(id);});
        return result;
    }
    static ObjectNode revisions(JsonNode value) {
        ObjectNode revisions=JSON.objectNode(),meta=revisions.putObject("metadata");
        value.fields().forEachRemaining(e->{if(!StateDelta.COLLECTIONS.contains(e.getKey()))meta.put(e.getKey(),revision(e.getValue()));});
        for(String name:StateDelta.COLLECTIONS) {
            ObjectNode versions=revisions.putObject(name);
            value.path(name).forEach(row->versions.put(StateDelta.key(name,row),revision(row)));
        }
        return revisions;
    }
    static ObjectNode state(JsonNode full,JsonNode known) {
        ObjectNode result=JSON.objectNode(),collections=result.putObject("collections");ArrayNode ops=result.putArray("ops");
        ObjectNode revisions=revisions(full);result.set("cache_revisions",revisions);
        for(String name:StateDelta.COLLECTIONS) {
            ObjectNode change=collections.putObject(name);
            ArrayNode added=change.putArray("added"),removed=change.putArray("removed_ids"),order=change.putArray("order");
            full.path(name).forEach(row->{
                String id=StateDelta.key(name,row);order.add(id);
                if(!revisions.path(name).path(id).equals(known.path(name).path(id)))added.add(row);
            });
            known.path(name).fieldNames().forEachRemaining(id->{if(!revisions.path(name).has(id))removed.add(id);});
        }
        known.path("metadata").fieldNames().forEachRemaining(key->{
            if(!revisions.path("metadata").has(key))ops.addObject().put("op","remove").putArray("path").add(key);
        });
        full.fields().forEachRemaining(e->{
            if(!StateDelta.COLLECTIONS.contains(e.getKey())&&!revisions.path("metadata").path(e.getKey()).equals(known.path("metadata").path(e.getKey()))) {
                ObjectNode op=ops.addObject().put("op","set");op.putArray("path").add(e.getKey());op.set("value",e.getValue());
            }
        });
        return result;
    }
}
