package dev.relay;

import jakarta.servlet.http.HttpServletRequest;
import java.net.URI;
import java.util.Locale;
import org.springframework.core.env.Environment;
import org.springframework.stereotype.Component;

/** One public origin for raw guides, installer defaults and browser instructions. */
@Component
final class PublicOrigin {
    static final String DEFAULT = "https://relay.chaojibot.com";
    private final String configured;

    PublicOrigin(Environment environment) {
        String value = environment.getProperty("relay.public-origin", "").trim();
        if(value.isEmpty())value=environment.getProperty("relay.auth.public-origin", "").trim();
        configured=value.isEmpty()?null:normalize(value);
    }

    String get(HttpServletRequest request) {
        if(configured!=null)return configured;
        try {
            String host=request.getServerName();
            if(host.contains(":")&&!host.startsWith("["))host="["+host+"]";
            int port=request.getServerPort();
            boolean standard=(request.getScheme().equals("https")&&port==443)||(request.getScheme().equals("http")&&port==80);
            return normalize(request.getScheme()+"://"+host+(standard?"":":"+port));
        } catch(IllegalArgumentException e) {throw new ApiException(400,"服务地址无效");}
    }

    static String normalize(String value) {
        try {
            URI uri=URI.create(value);
            String scheme=uri.getScheme(),host=uri.getHost();
            if(!("https".equals(scheme)||"http".equals(scheme))||host==null||uri.getRawUserInfo()!=null
                ||uri.getRawQuery()!=null||uri.getRawFragment()!=null
                ||!(uri.getRawPath().isEmpty()||uri.getRawPath().equals("/"))
                ||uri.getPort()==0||uri.getPort()>65535||!host.chars().allMatch(c->Character.isLetterOrDigit(c)||".[]:-".indexOf(c)>=0))
                throw new IllegalArgumentException();
            int port=uri.getPort();
            boolean standard=port<0||(scheme.equals("https")&&port==443)||(scheme.equals("http")&&port==80);
            return scheme+"://"+host.toLowerCase(Locale.ROOT)+(standard?"":":"+port);
        } catch(IllegalArgumentException e) {throw new IllegalArgumentException("Public origin must be an HTTP(S) origin without a path, credentials or query",e);}
    }
}
