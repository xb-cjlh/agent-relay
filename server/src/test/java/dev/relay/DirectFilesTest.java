package dev.relay;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.Mockito.*;
import static dev.relay.Values.*;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.nio.file.Path;
import java.util.*;
import javax.sql.DataSource;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import java.nio.charset.StandardCharsets;

class DirectFilesTest {
    @TempDir Path temp;
    @Test void grantIsPathBoundAndSignedWithDeviceSecret() throws Exception {
        var json=new ObjectMapper();
        Store store=spy(new Store(temp.toString(),json,mock(DataSource.class),mock(OssImages.class)));
        doReturn(map("capabilities",json.writeValueAsString(map("direct_files",map("version",1,"port",1234))),"token_hash","device-token-hash")).when(store).device("dev_one");
        var result=object(DirectFiles.grant(store,"dev_one",map("path","/tmp/one.txt")));
        String ticket=text(result.get("ticket"));String[] parts=ticket.split("\\.");
        var claims=json.readValue(Base64.getUrlDecoder().decode(parts[1]),Map.class);
        assertEquals("/tmp/one.txt",claims.get("path"));assertEquals("dev_one",claims.get("device"));assertEquals("relay-direct-v1",claims.get("aud"));
        assertTrue(number(claims.get("exp"))>now()+295);assertTrue(number(claims.get("exp"))<=now()+300);
        Mac mac=Mac.getInstance("HmacSHA256");mac.init(new SecretKeySpec("device-token-hash".getBytes(StandardCharsets.UTF_8),"HmacSHA256"));
        assertEquals("rd1."+parts[1]+"."+Base64.getUrlEncoder().withoutPadding().encodeToString(mac.doFinal(parts[1].getBytes(StandardCharsets.US_ASCII))),ticket);
        assertNotEquals(ticket,DirectFiles.sign("other-device",parts[1]));
        assertThrows(ApiException.class,()->DirectFiles.grant(store,"dev_one",map("path","/tmp/\nfile")));
    }
    @Test void ownershipIsCheckedBeforeGrantingAccess() {
        Store store=mock(Store.class);when(store.device("dev_other")).thenThrow(new ApiException(404,"not found"));
        assertThrows(ApiException.class,()->DirectFiles.grant(store,"dev_other",map("path","/tmp/file")));
    }
}
