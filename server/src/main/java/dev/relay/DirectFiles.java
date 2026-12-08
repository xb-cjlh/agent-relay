package dev.relay;

import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.Map;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import static dev.relay.Values.*;

/** Path-bound LAN grants; file contents never enter the service. */
final class DirectFiles {
    static Object grant(Store store,String id,Map<String,Object> body) throws Exception {
        var device=store.device(id);
        Object raw=object(store.decode(device.get("capabilities"))).get("direct_files");
        if(!(raw instanceof Map<?,?>))throw new ApiException(409,"设备尚未启用局域网直传");
        var direct=object(raw);
        if(!Integer.valueOf(1).equals(direct.get("version")) && !Long.valueOf(1).equals(direct.get("version")))throw new ApiException(409,"设备尚未启用局域网直传");
        String path=required(body,"path",8192);
        if(path.chars().anyMatch(Character::isISOControl))throw new ApiException("文件路径无效");
        long expires=(long)now()+300;
        var claims=map("aud","relay-direct-v1","device",id,"path",path,"exp",expires,"nonce",token());
        String encoded=Base64.getUrlEncoder().withoutPadding().encodeToString(store.json.writeValueAsBytes(claims));
        return map("ticket",sign(text(device.get("token_hash")),encoded),"expires_at",expires,"direct",direct);
    }
    static String sign(String key,String payload) throws Exception {
        Mac mac=Mac.getInstance("HmacSHA256");
        mac.init(new SecretKeySpec(key.getBytes(StandardCharsets.UTF_8),"HmacSHA256"));
        return "rd1."+payload+"."+Base64.getUrlEncoder().withoutPadding().encodeToString(mac.doFinal(payload.getBytes(StandardCharsets.US_ASCII)));
    }
}
