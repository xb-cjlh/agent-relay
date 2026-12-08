package dev.relay;

import java.nio.file.*;
import java.util.Map;
import com.fasterxml.jackson.databind.ObjectMapper;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import static org.junit.jupiter.api.Assertions.*;

class DesktopDownloadsTest {
    @TempDir Path directory;
    void release(String version) throws Exception {
        Path root=directory.resolve("desktop"), folder=root.resolve(version);
        Files.createDirectories(folder);
        String name="Relay-"+version+"-universal.dmg";
        Files.write(folder.resolve(name),new byte[]{1,2,3,4});
        Files.writeString(root.resolve("current.json"),new ObjectMapper().writeValueAsString(Map.of(
            "version",version,"url","/downloads/desktop/"+version+"/"+name)));
    }
    @Test void latestRedirectUpdatesWithoutRestartAndFilesSupportHead() throws Exception {
        var downloads=new DesktopDownloads(directory);
        release("0.3.0");
        var response=downloads.get("/downloads/mac",false);
        assertEquals(302,response.getStatusCode().value());
        assertEquals("/downloads/desktop/0.3.0/Relay-0.3.0-universal.dmg",response.getHeaders().getLocation().toString());
        assertEquals("no-store",response.getHeaders().getCacheControl());
        var head=downloads.get(response.getHeaders().getLocation().toString(),true);
        assertNull(head.getBody());
        assertEquals(4,head.getHeaders().getContentLength());
        assertTrue(head.getHeaders().getContentDisposition().isAttachment());
        assertTrue(head.getHeaders().getCacheControl().contains("immutable"));
        release("0.3.1");
        assertTrue(downloads.get("/downloads/mac",true).getHeaders().getLocation().toString().contains("0.3.1"));
    }
    @Test void rejectsMissingReleasesTraversalAndOutsideSymlinks() throws Exception {
        var downloads=new DesktopDownloads(directory);
        assertThrows(ApiException.class,()->downloads.get("/downloads/mac",false));
        release("0.3.0");
        for(String path:new String[]{"/downloads/desktop/../secret","/downloads/desktop/0.3.0/../../secret",
            "/downloads/desktop/0.3.0/Relay-0.2.0-universal.dmg","/downloads/desktop/0.3.0/relayctl"})
            assertThrows(ApiException.class,()->downloads.get(path,false));
        var target=directory.resolve("desktop/0.3.0/Relay-0.3.0-universal.dmg");
        Files.delete(target);
        Path secret=directory.resolve("secret");Files.writeString(secret,"private");
        Files.createSymbolicLink(target,secret);
        assertThrows(ApiException.class,()->downloads.get("/downloads/mac",false));
        assertThrows(ApiException.class,()->downloads.get("/downloads/desktop/0.3.0/Relay-0.3.0-universal.dmg",false));
    }
}
