package dev.relay;

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import org.junit.jupiter.api.Test;
import java.util.*;
import static org.junit.jupiter.api.Assertions.*;

class StateDeltaTest {
    private final ObjectMapper json=new ObjectMapper();
    private JsonNode state(Object... agents) {
        return json.valueToTree(Map.of("agents",List.of(agents),"devices",List.of(Map.of("id","device","online",true,"last_seen",1)),"jobs",List.of(),"artifacts",List.of(),"server_time",1));
    }
    @Test void heartbeatsAndClockDoNotProduceChangesButOfflineDoes() {
        ObjectNode before=(ObjectNode)state(),after=before.deepCopy();
        after.put("server_time",2);((ObjectNode)after.path("devices").get(0)).put("last_seen",2);
        assertNull(StateDelta.between(StateDelta.normalize(before),StateDelta.normalize(after)));
        ((ObjectNode)after.path("devices").get(0)).put("online",false);
        var change=StateDelta.between(StateDelta.normalize(before),StateDelta.normalize(after));
        assertEquals("online",change.at("/collections/devices/patches/0/ops/0/path/0").asText());
        assertFalse(change.at("/collections/devices/patches/0/ops/0/value").asBoolean());
        assertEquals(1,before.path("devices").get(0).path("last_seen").asInt());
    }
    @Test void reorderAndSingleFieldUpdatesDoNotResendOtherEntities() {
        String prefix="previous preview ".repeat(1000);
        var one=Map.of("id","one","preview",prefix);var two=Map.of("id","two","preview","unchanged");
        var delta=StateDelta.between(state(one,two),state(two,Map.of("id","one","preview",prefix+"new")));
        assertEquals("two",delta.at("/collections/agents/order/0").asText());
        assertTrue(delta.at("/collections/agents/added").isEmpty());
        assertEquals(1,delta.at("/collections/agents/patches").size());
        assertEquals("append",delta.at("/collections/agents/patches/0/ops/0/op").asText());
        assertFalse(delta.toString().contains(prefix));assertFalse(delta.toString().contains("unchanged"));
    }
    @Test void addRemoveAndDirectoryKeysRemainUnambiguous() {
        ObjectNode before=(ObjectNode)state(Map.of("id","old")),after=(ObjectNode)state(Map.of("id","new"));
        before.set("directories",json.valueToTree(List.of(Map.of("device_id","a","cwd","/x:y"))));
        after.set("directories",json.valueToTree(List.of(Map.of("device_id","b","cwd","/x:y"))));
        after.putNull("selected_agent");
        var delta=StateDelta.between(before,after);
        assertEquals("old",delta.at("/collections/agents/removed_ids/0").asText());
        assertEquals("new",delta.at("/collections/agents/added/0/id").asText());
        assertEquals("[\"a\",\"/x:y\"]",delta.at("/collections/directories/removed_ids/0").asText());
        assertEquals("selected_agent",delta.at("/ops/0/path/0").asText());
    }
}
