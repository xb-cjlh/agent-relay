package dev.relay;

import java.nio.file.*;
import java.nio.charset.StandardCharsets;
import jakarta.servlet.http.HttpServletRequest;
import java.security.MessageDigest;
import java.util.HexFormat;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.core.io.ClassPathResource;
import org.springframework.core.io.FileSystemResource;
import org.springframework.http.*;
import org.springframework.stereotype.Component;

@Component
final class PublicContent {
    private static final Set<String> CACHEABLE_ASSETS = Set.of("/view-cache.js","/state-stream.js","/conversation-stream.js","/app.js","/voice-input.js","/notifications.js","/manifest.webmanifest","/icons/relay-192.png","/icons/relay-512.png","/diagrams.js","/diagram-renderer.js","/diagram.css","/vendor/mermaid.min.js","/file-cache.js","/file-preview.js","/file-text.js","/account.js","/image-upload.js","/style.css","/favicon.svg","/docs.js","/docs.css","/vendor/spark-md5.min.js","/vendor/markdown-it.min.js");
    static boolean mermaidModule(String path) { return path.matches("/vendor/mermaid-12\\.3\\.0/(mermaid\\.esm\\.min\\.mjs|relay-common-v1\\.mjs|chunks/mermaid\\.esm\\.min/[a-zA-Z0-9_-]+\\.mjs)"); }
    static boolean mathAsset(String path) { return path.matches("/vendor/(katex-0\\.19\\.1/(katex\\.min\\.(js|css)|LICENSE|fonts/KaTeX_[a-zA-Z0-9_-]+\\.(woff2?|ttf))|markdown-it-texmath(-1\\.0\\.0\\.js|\\.LICENSE))"); }
    static boolean cacheableAsset(String path) { return path.equals("/file-hash-worker.js") || path.equals("/vendor/js-sha256-0.11.1.min.js") || path.equals("/tool-activity.js") || CACHEABLE_ASSETS.contains(path) || mermaidModule(path) || mathAsset(path) || path.equals("/math.js") || path.equals("/math.css"); }
    private final Path downloads;
    private final DesktopDownloads desktop;
    private final PublicOrigin origin;
    private final Map<String,String> assetTags = new ConcurrentHashMap<>();
    PublicContent(@Value("${relay.downloads:./dist/downloads}") String downloads,PublicOrigin origin) {
        this.downloads=Path.of(downloads).toAbsolutePath().normalize();
        this.desktop=new DesktopDownloads(this.downloads);
        this.origin=origin;
    }
    ResponseEntity<?> get(String path, boolean head,HttpServletRequest request) throws Exception {
        if(path.equals("/public-config.js")) {
            byte[] bytes=("window.RelayPublicConfig=Object.freeze({server:\""+origin.get(request)+"\"});\n").getBytes(StandardCharsets.UTF_8);
            return ResponseEntity.ok().contentType(MediaType.parseMediaType("text/javascript;charset=UTF-8"))
                .cacheControl(CacheControl.noStore()).contentLength(bytes.length).body(head?null:bytes);
        }
        var download=desktop.get(path,head);
        if(download!=null)return download;
        String file=Map.ofEntries(
            Map.entry("/","static/index.html"), Map.entry("/app.js","static/app.js"), Map.entry("/tool-activity.js","static/tool-activity.js"),
            Map.entry("/conversation-stream.js","static/conversation-stream.js"),
            Map.entry("/state-stream.js","static/state-stream.js"),
            Map.entry("/view-cache.js","static/view-cache.js"),
            Map.entry("/voice-input.js","static/voice-input.js"),
            Map.entry("/math.js","static/math.js"), Map.entry("/math.css","static/math.css"),
            Map.entry("/share","static/share.html"), Map.entry("/share/","static/share.html"),
            Map.entry("/file","static/share.html"), Map.entry("/file/","static/share.html"),
            Map.entry("/html-preview.html","static/html-preview.html"), Map.entry("/html-renderer.js","static/html-renderer.js"),
            Map.entry("/vendor/idiomorph-0.8.0.min.js","static/vendor/idiomorph-0.8.0.min.js"),
            Map.entry("/vendor/idiomorph.LICENSE","static/vendor/idiomorph.LICENSE"),
            Map.entry("/share.js","static/share.js"), Map.entry("/share.css","static/share.css"),
            Map.entry("/account.js","static/account.js"),
            Map.entry("/notifications.js","static/notifications.js"), Map.entry("/sw.js","static/sw.js"),
            Map.entry("/manifest.webmanifest","static/manifest.webmanifest"),
            Map.entry("/icons/relay-192.png","static/icons/relay-192.png"), Map.entry("/icons/relay-512.png","static/icons/relay-512.png"),
            Map.entry("/diagrams.js","static/diagrams.js"), Map.entry("/diagram.html","static/diagram.html"),
            Map.entry("/diagram-renderer.js","static/diagram-renderer.js"), Map.entry("/diagram.css","static/diagram.css"),
            Map.entry("/vendor/mermaid.min.js","static/vendor/mermaid.min.js"), Map.entry("/vendor/mermaid.LICENSE","static/vendor/mermaid.LICENSE"),
            Map.entry("/file-preview.js","static/file-preview.js"), Map.entry("/file-text.js","static/file-text.js"),
            Map.entry("/file-cache.js","static/file-cache.js"),
            Map.entry("/image-upload.js","static/image-upload.js"),
            Map.entry("/file-hash-worker.js","static/file-hash-worker.js"),
            Map.entry("/vendor/js-sha256-0.11.1.min.js","static/vendor/js-sha256-0.11.1.min.js"),
            Map.entry("/vendor/spark-md5.min.js","static/vendor/spark-md5.min.js"),
            Map.entry("/vendor/spark-md5.LICENSE","static/vendor/spark-md5.LICENSE"),
            Map.entry("/vendor/markdown-it.min.js","static/vendor/markdown-it.min.js"),
            Map.entry("/vendor/markdown-it.LICENSE","static/vendor/markdown-it.LICENSE"),
            Map.entry("/style.css","static/style.css"), Map.entry("/favicon.svg","static/favicon.svg"),
            Map.entry("/docs","static/docs.html"), Map.entry("/docs/","static/docs.html"),
            Map.entry("/docs.js","static/docs.js"), Map.entry("/docs.css","static/docs.css"),
            Map.entry("/docs/install.md","public/install.md"), Map.entry("/install.sh","public/install.sh"),
            Map.entry("/docs/images.md","public/images.md"),
            Map.entry("/install-agent.md","public/install-agent.md"),
            Map.entry("/skills/agent-bridge/SKILL.md","public/agent-bridge/SKILL.md")
        ).get(path);
        if (mermaidModule(path) || mathAsset(path)) file="static"+path;
        if (file!=null) {
            var resource=new ClassPathResource(file);
            if(!resource.exists())throw new ApiException(404,"页面不存在");
            if(Set.of("/docs/install.md","/docs/images.md","/install-agent.md","/install.sh","/skills/agent-bridge/SKILL.md").contains(path)) {
                byte[] bytes;
                try(var in=resource.getInputStream()) {
                    bytes=new String(in.readAllBytes(),StandardCharsets.UTF_8).replace(PublicOrigin.DEFAULT,origin.get(request)).getBytes(StandardCharsets.UTF_8);
                }
                return ResponseEntity.ok().contentType(MediaType.parseMediaType("text/plain;charset=UTF-8"))
                    .cacheControl(CacheControl.noStore()).contentLength(bytes.length).body(head?null:bytes);
            }
            String mime=file.endsWith(".html") ? "text/html;charset=UTF-8" : file.endsWith(".css") ? "text/css;charset=UTF-8" : file.endsWith(".js") || file.endsWith(".mjs") ? "text/javascript;charset=UTF-8" : file.endsWith(".woff2") ? "font/woff2" : file.endsWith(".woff") ? "font/woff" : file.endsWith(".ttf") ? "font/ttf" : file.endsWith(".webmanifest") ? "application/manifest+json" : file.endsWith(".png") ? "image/png" : file.endsWith(".svg") ? "image/svg+xml" : "text/plain;charset=UTF-8";
            var response=ResponseEntity.ok().contentType(MediaType.parseMediaType(mime)).contentLength(resource.contentLength());
            // Public versioned modules are also used by the opaque sandbox.
            // They contain no credentials and never accept credentialed CORS.
            if(mermaidModule(path)) return response.header("Access-Control-Allow-Origin","*").header("Cache-Control","public, max-age=31536000, immutable").body(head ? null : resource);
            if(mathAsset(path)) return response.header("Cache-Control","public, max-age=31536000, immutable").body(head ? null : resource);
            if(path.equals("/vendor/idiomorph-0.8.0.min.js"))return response.header("Cache-Control","public, max-age=31536000, immutable").body(head ? null : resource);
            if (cacheableAsset(path)) {
                String tag=assetTags.get(file);
                if (tag==null) {
                    try (var in=resource.getInputStream()) {
                        tag="W/\""+HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(in.readAllBytes()))+"\"";
                    }
                    assetTags.put(file,tag);
                }
                // Cache public assets, but validate their content on each visit so
                // unversioned URLs immediately pick up a deployed update.
                response.cacheControl(CacheControl.noCache().cachePublic()).eTag(tag);
            }
            if(path.equals("/sw.js"))response.header("Cache-Control","no-store");
            return response.body(head ? null : resource);
        }
        if (path.equals("/downloads/current.json") || path.matches("/downloads/[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}/(SHA256SUMS|relayctl-(darwin|linux)-(amd64|arm64))")) {
            Path target=downloads.resolve(path.substring("/downloads/".length())).normalize();
            if (!target.startsWith(downloads) || !Files.isRegularFile(target) || !target.toRealPath().startsWith(downloads.toRealPath())) throw new ApiException(404,"安装包尚未发布");
            String mime=path.endsWith(".json") ? "application/json" : path.endsWith("SHA256SUMS") ? "text/plain;charset=UTF-8" : "application/octet-stream";
            var response=ResponseEntity.ok().contentType(MediaType.parseMediaType(mime)).contentLength(Files.size(target));
            if (mime.equals("application/octet-stream")) response.header("Content-Disposition","attachment; filename=\""+target.getFileName()+"\"");
            return response.body(head ? null : new FileSystemResource(target));
        }
        throw new ApiException(404,"页面不存在");
    }
}
