package dev.relay;

import static org.junit.jupiter.api.Assertions.*;
import java.nio.charset.StandardCharsets;
import org.junit.jupiter.api.Test;
import org.springframework.mock.env.MockEnvironment;
import org.springframework.mock.web.MockHttpServletRequest;

class PublicOriginTest {
    private MockHttpServletRequest request(String scheme,String host,int port) {
        var request=new MockHttpServletRequest();request.setScheme(scheme);request.setServerName(host);request.setServerPort(port);return request;
    }
    @Test void rawGuidesInstallerAndSkillFollowEachRequestWithoutSharedCache() throws Exception {
        var content=new PublicContent("unused",new PublicOrigin(new MockEnvironment()));
        for(String host:new String[]{"relay-one.example.com","relay-two.example.com"}) {
            var request=request("https",host,443);
            for(String path:new String[]{"/docs/install.md","/docs/images.md","/install-agent.md","/install.sh","/skills/agent-bridge/SKILL.md","/public-config.js"}) {
                var response=content.get(path,false,request);
                byte[] bytes=(byte[])response.getBody();String text=new String(bytes,StandardCharsets.UTF_8);
                assertTrue(text.contains("https://"+host),path);
                assertFalse(text.contains(PublicOrigin.DEFAULT),path);
                assertEquals("no-store",response.getHeaders().getCacheControl());
                var head=content.get(path,true,request);
                assertNull(head.getBody());assertEquals(bytes.length,head.getHeaders().getContentLength());
            }
        }
    }
    @Test void configuredPublicOriginAndAuthOriginWorkBehindAProxy() {
        var request=request("http","internal",8765);
        assertEquals("https://relay.example.com",new PublicOrigin(new MockEnvironment().withProperty("relay.auth.public-origin","https://relay.example.com/")).get(request));
        assertEquals("https://public.example.com:8443",new PublicOrigin(new MockEnvironment().withProperty("relay.auth.public-origin","https://auth.example.com").withProperty("relay.public-origin","https://public.example.com:8443/")).get(request));
        assertEquals("http://localhost:8765",new PublicOrigin(new MockEnvironment()).get(request("http","localhost",8765)));
        assertEquals("http://[::1]:8765",new PublicOrigin(new MockEnvironment()).get(request("http","::1",8765)));
        request.addHeader("X-Forwarded-Host","attacker.example.com");
        assertEquals("http://internal:8765",new PublicOrigin(new MockEnvironment()).get(request));
    }
    @Test void rejectOriginsThatCouldAlterShellExamplesOrJavascript() {
        for(String value:new String[]{"https://user:secret@example.com","https://example.com/path","https://example.com/?q=1","https://example.com/#fragment","https://example.com:0","https://example.com:99999","javascript:alert(1)","https://example.com'", "https://example.com/$(id)","https://example.com/`id`"})
            assertThrows(IllegalArgumentException.class,()->new PublicOrigin(new MockEnvironment().withProperty("relay.public-origin",value)),value);
    }
}
