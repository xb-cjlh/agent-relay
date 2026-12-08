package dev.relay;

import com.fasterxml.jackson.databind.*;
import org.junit.jupiter.api.Test;
import java.util.*;
import static org.junit.jupiter.api.Assertions.*;

class ConversationDeltaTest {
    private final ObjectMapper json=new ObjectMapper();
    private JsonNode view(Object... messages) {
        return json.valueToTree(Map.of("messages",List.of(messages),"agent",Map.of("id","agt_one"),"active_jobs",List.of(),"approvals",List.of(),"suppressed_message_ids",List.of()));
    }
    @Test void unchangedConversationSendsNothing() {
        JsonNode snapshot=view(Map.of("id","one","content","already delivered"));
        assertNull(ConversationDelta.between(snapshot,snapshot.deepCopy()));
    }
    @Test void growingTextAndSegmentsContainOnlyNewCharacters() {
        String prefix="旧内容🙂".repeat(10000);
        JsonNode before=view(Map.of("id","one","content",prefix,"segments",List.of(Map.of("content",prefix))));
        JsonNode after=view(Map.of("id","one","content",prefix+"new🙂","segments",List.of(Map.of("content",prefix+"new🙂"))));
        JsonNode delta=ConversationDelta.between(before,after);
        assertTrue(delta.path("messages").isEmpty());
        JsonNode ops=delta.path("patches").get(0).path("ops");
        assertEquals(2,ops.size());
        for(JsonNode op:ops) {
            assertEquals("append",op.path("op").asText());assertEquals(prefix.length(),op.path("offset").asInt());assertEquals("new🙂",op.path("value").asText());
        }
        assertTrue(delta.toString().length()<1000);
    }
    @Test void replacementRemovalsAndStatusAreIncluded() {
        JsonNode before=view(Map.of("id","one","content","old","status","running"),Map.of("id","removed","content","duplicate"));
        JsonNode after=view(Map.of("id","one","content","corrected","status","succeeded"),Map.of("id","new","content","hello"));
        JsonNode delta=ConversationDelta.between(before,after);
        assertEquals("new",delta.path("messages").get(0).path("id").asText());
        assertEquals("removed",delta.path("removed_ids").get(0).asText());
        assertEquals(2,delta.path("patches").get(0).path("ops").size());
        assertEquals("set",delta.path("patches").get(0).path("ops").get(0).path("op").asText());
    }
    @Test void firstPageIsBoundedWithoutTreatingOlderMessagesAsDeleted() {
        List<Object> messages=new ArrayList<>();for(int i=0;i<150;i++)messages.add(Map.of("id","m"+i,"content","message"));
        JsonNode full=view(messages.toArray()),page=ConversationDelta.recent(full);
        assertEquals(100,page.path("messages").size());assertTrue(page.path("has_more").asBoolean());
        assertEquals(150,page.path("message_ids").size());
        assertEquals("m50",page.path("messages").get(0).path("id").asText());
        assertEquals(150,full.path("messages").size());
        messages.add(Map.of("id","m150","content","new"));
        JsonNode delta=ConversationDelta.between(full,view(messages.toArray()));
        assertEquals(1,delta.path("messages").size());assertTrue(delta.path("removed_ids").isEmpty());
        messages.set(0,Map.of("id","m0","content","corrected old message"));
        delta=ConversationDelta.between(full,view(messages.toArray()));
        assertEquals("corrected old message",delta.path("messages").get(0).path("content").asText());
    }
}
