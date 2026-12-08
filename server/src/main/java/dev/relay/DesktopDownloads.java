package dev.relay;

import com.fasterxml.jackson.databind.ObjectMapper;
import java.net.URI;
import java.nio.file.*;
import java.util.Map;
import java.util.concurrent.TimeUnit;
import org.springframework.core.io.FileSystemResource;
import org.springframework.http.*;

/** Public Mac releases share the configured downloads directory with the CLI. */
final class DesktopDownloads {
    private static final String PREFIX = "/downloads/desktop/";
    private static final String VERSION = "[0-9]+\\.[0-9]+\\.[0-9]+(?:-[A-Za-z0-9.-]+)?";
    private final Path root;
    DesktopDownloads(Path downloads) { root = downloads.resolve("desktop"); }

    static boolean versionedAsset(String path) {
        if (!path.startsWith(PREFIX)) return false;
        String[] parts = path.substring(PREFIX.length()).split("/", -1);
        return parts.length == 2 && parts[0].matches(VERSION)
            && (parts[1].equals("SHA256SUMS") || parts[1].equals("Relay-" + parts[0] + "-universal.dmg"));
    }

    ResponseEntity<?> get(String path, boolean head) throws Exception {
        if (path.equals("/downloads/mac")) {
            Path manifest = file("current.json");
            if (Files.size(manifest) > 16384) throw unavailable();
            Map<?,?> release = new ObjectMapper().readValue(Files.readAllBytes(manifest), Map.class);
            String version = String.valueOf(release.get("version"));
            if (!version.matches(VERSION)) throw unavailable();
            String name = "Relay-" + version + "-universal.dmg";
            String target = PREFIX + version + "/" + name;
            if (!target.equals(release.get("url"))) throw unavailable();
            file(version + "/" + name);
            return ResponseEntity.status(HttpStatus.FOUND).location(URI.create(target))
                .cacheControl(CacheControl.noStore()).build();
        }
        if (!path.startsWith(PREFIX)) return null;
        String relative = path.substring(PREFIX.length());
        boolean manifest = relative.equals("current.json");
        if (!manifest && !versionedAsset(path)) throw unavailable();
        Path target = file(relative);
        String mime = manifest ? "application/json" : relative.endsWith(".dmg") ? "application/x-apple-diskimage" : "text/plain;charset=UTF-8";
        var response = ResponseEntity.ok().contentType(MediaType.parseMediaType(mime)).contentLength(Files.size(target))
            .cacheControl(manifest ? CacheControl.noStore() : CacheControl.maxAge(365, TimeUnit.DAYS).cachePublic().immutable());
        if (relative.endsWith(".dmg")) response.header(HttpHeaders.CONTENT_DISPOSITION,
            "attachment; filename=\"" + target.getFileName() + "\"");
        return response.body(head ? null : new FileSystemResource(target));
    }
    private Path file(String relative) throws Exception {
        Path target = root.resolve(relative).normalize();
        if (!target.startsWith(root) || !Files.isRegularFile(target) || !target.toRealPath().startsWith(root.toRealPath()))
            throw unavailable();
        return target;
    }
    private static ApiException unavailable() { return new ApiException(404, "此服务端尚未发布 Mac 客户端"); }
}
