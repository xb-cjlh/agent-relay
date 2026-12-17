package dev.relay;

import jakarta.servlet.http.HttpServletRequest;
import org.springframework.http.*;
import org.springframework.web.bind.annotation.*;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.*;
import static dev.relay.Values.*;

@RestController
final class ApiController {
    private final Store store;
    private final PublicContent content;
    private final AuthService auth;
    private final ImageStore images;
    private final AttachmentStore files;
    private final ShareStore shares;
    private final NotificationStore notifications;
    private final ConversationStreams streams;
    ApiController(Store store, PublicContent content,AuthService auth,ImageStore images,AttachmentStore files,ShareStore shares,NotificationStore notifications,ConversationStreams streams) { this.store=store; this.content=content;this.auth=auth;this.images=images;this.files=files;this.shares=shares;this.notifications=notifications;this.streams=streams; }

    @GetMapping("/api/agents/{agent}/messages/stream")
    ResponseEntity<org.springframework.web.servlet.mvc.method.annotation.SseEmitter> conversationStream(HttpServletRequest request,@PathVariable String agent) throws Exception {
        return streams.open(request,agent);
    }

    @GetMapping("/api/state/stream")
    ResponseEntity<org.springframework.web.servlet.mvc.method.annotation.SseEmitter> stateStream(HttpServletRequest request) throws Exception {
        return streams.state(request);
    }

    @PostMapping("/api/agents/{agent}/messages/sync")
    Object syncConversation(HttpServletRequest request,@PathVariable String agent,@RequestBody com.fasterxml.jackson.databind.JsonNode body) throws Exception {
        return streams.sync(request,agent,body.path("versions"));
    }

    @PostMapping("/api/state/sync")
    Object syncState(HttpServletRequest request,@RequestBody com.fasterxml.jackson.databind.JsonNode body) throws Exception {
        return streams.sync(request,null,body.path("versions"));
    }

    @RequestMapping("/**")
    ResponseEntity<?> handle(HttpServletRequest request) throws Exception {
        String path=request.getRequestURI(), method=request.getMethod();
        if (method.equals("GET") && path.equals("/healthz")) { boolean ok=store.healthy(); return ResponseEntity.status(ok ? 200 : 503).body(map("ok",ok)); }
        if (!path.startsWith("/api/")) {
            if (!method.equals("GET") && !method.equals("HEAD")) throw new ApiException(405,"不支持此方法");
            return content.get(path,method.equals("HEAD"),request);
        }
        synchronized (store) {
          if(path.startsWith("/api/shared/")) {
            if(!method.equals("GET"))throw new ApiException(405,"分享仅支持查看");
            try(Store.Transaction tx=store.transaction()) {
                var share=shares.resolve(request.getHeader("Authorization"),Set.of("/api/shared/content","/api/shared/conversation").contains(path));Object result;
                if(path.equals("/api/shared/content"))result=shares.content(share,request.getParameter("before"));
                else if(path.equals("/api/shared/conversation"))result=shares.view(share,request.getParameter("before"));
                else if(path.equals("/api/shared/file/url"))result=shares.fileUrl(share);
                else if(path.matches("/api/shared/images/img_[a-zA-Z0-9]+/url"))result=shares.resource(share,path.split("/")[4],true);
                else if(path.matches("/api/shared/attachments/att_[a-zA-Z0-9]+/url"))result=shares.resource(share,path.split("/")[4],false);
                else throw new ApiException(404,"接口不存在");
                tx.commit();return ResponseEntity.ok(result);
            }
          }
          Map<String,Object> body=Map.of();
          if(method.equals("POST")) {
            if(request.getContentLengthLong()>MAX_BODY)throw new ApiException(413,"请求体超过大小限制");
            byte[] bytes=request.getInputStream().readNBytes(MAX_BODY+1);
            if(bytes.length==0||bytes.length>MAX_BODY)throw new ApiException(413,"请求体为空或超过大小限制");
            try{body=object(store.json.readValue(bytes,Object.class));}catch(com.fasterxml.jackson.core.JsonProcessingException e){throw new ApiException("JSON 格式无效");}
          }
          if(path.startsWith("/api/auth/")||path.equals("/api/agent/keys")||path.startsWith("/api/agent/keys/")) return auth.handle(request,path,body);
          auth.csrf(request);
          try (Store.Transaction transaction=store.transaction()) {
            String authorization=request.getHeader("Authorization"); String secret=authorization!=null && authorization.startsWith("Bearer ") ? authorization.substring(7) : "";
            var identity=auth.authenticate(request);
            var devices = identity==null && !secret.isEmpty() ? store.rows("SELECT id,owner_user_id FROM devices WHERE token_hash=? AND merged_into IS NULL"+(path.startsWith("/api/device/") ? " FOR UPDATE" : ""),hash(secret)) : List.<Map<String,Object>>of();
            String deviceId=devices.isEmpty()?null:text(devices.get(0).get("id"));
            if (identity==null && deviceId==null) throw new ApiException(401,"请登录，或使用有效的 SK");
            if (path.startsWith("/api/device/")) { if (deviceId==null) throw new ApiException(403,"此接口需要设备令牌"); }
            else if (identity==null) throw new ApiException(403,"此接口需要账号 SK 或网页登录");
            store.owner(identity!=null?identity.userId():text(devices.get(0).get("owner_user_id")));
            store.reconcile();
            var result=route(method,path,request,deviceId,body);
            transaction.commit();
            return result;
          } finally {store.clearOwner();}
        }
    }

    ResponseEntity<?> route(String method,String path,HttpServletRequest request,String deviceId,Map<String,Object> body) throws Exception {
        Object result;
        String cursor=request.getParameter("before");
        if (method.equals("GET") && path.equals("/api/state")) result="web".equals(request.getParameter("view"))
            ? store.snapshot(true,request.getParameter("device"),request.getParameter("q"),request.getParameter("through"),request.getParameter("selected"),
                "directory".equals(request.getParameter("organization")),request.getParameter("directory_device"),request.getParameter("cwd"),"favorites".equals(request.getParameter("organization"))) : store.snapshot();
        else if (method.equals("GET") && path.equals("/api/agents")) result=store.sessions(request.getParameter("device"),request.getParameter("q"),cursor,request.getParameter("directory_device"),request.getParameter("cwd"),"favorites".equals(request.getParameter("organization")));
        else if (method.equals("GET") && path.equals("/api/directories")) result=store.recentDirectories(request.getParameter("device"));
        else if (method.equals("POST") && path.equals("/api/register")) result=store.register(body);
        else if(method.equals("POST")&&path.equals("/api/notifications"))result=notifications.create(body);
        else if(method.equals("GET")&&path.equals("/api/notifications"))result=notifications.list(cursor);
        else if(method.equals("GET")&&path.matches("/api/notifications/ntf_[a-zA-Z0-9]+"))result=notifications.get(path.split("/")[3]);
        else if(method.equals("POST")&&path.matches("/api/notifications/ntf_[a-zA-Z0-9]+/read"))result=notifications.read(path.split("/")[3]);
        else if(method.equals("GET")&&path.equals("/api/push/config"))result=notifications.configuration();
        else if(method.equals("POST")&&path.equals("/api/push/subscriptions")) {
            auth.browser(auth.authenticate(request),request);result=notifications.register(body,auth.cookie(request));
        }
        else if(method.equals("POST")&&path.equals("/api/push/subscriptions/revoke")) {
            auth.browser(auth.authenticate(request),request);result=notifications.unregister(body);
        }
        else if (method.equals("POST") && path.equals("/api/devices/merge")) result=store.mergeDevices(body);
        else if (method.equals("POST") && path.matches("/api/devices/dev_[a-zA-Z0-9]+/direct-file")) result=DirectFiles.grant(store,path.split("/")[3],body);
        else if (method.equals("POST") && path.equals("/api/agents")) result=store.createAgent(body);
        else if (method.equals("POST") && path.matches("/api/agents/[^/]+/settings")) result=store.updateAgentSettings(path.split("/")[3],body);
        else if (method.equals("GET") && path.matches("/api/agents/[^/]+/messages")) result=CacheSync.page(store.json.valueToTree(store.conversation(path.split("/")[3],cursor)));
        else if (method.equals("GET") && path.matches("/api/agents/[^/]+/share-preview")) result=shares.preview(path.split("/")[3],cursor);
        else if (method.equals("POST") && path.matches("/api/agents/[^/]+/shares")) result=shares.create(path.split("/")[3],body);
        else if (method.equals("GET") && path.matches("/api/agents/[^/]+/shares")) result=shares.listShares(path.split("/")[3]);
        else if (method.equals("POST") && path.equals("/api/file-shares")) result=shares.createFile(body);
        else if (method.equals("GET") && path.equals("/api/file-shares")) result=shares.listFileShares(request.getParameter("file"));
        else if (method.equals("POST") && path.matches("/api/shares/shr_[a-zA-Z0-9]+/revoke")) result=shares.revoke(path.split("/")[3]);
        else if (method.equals("POST") && path.equals("/api/jobs")) {
            List<Object> attachments=List.of(),uploadedFiles=List.of();
            if(body.containsKey("images")||body.containsKey("files")) {
                if(!"prompt".equals(body.get("kind")))throw new ApiException("只有会话消息支持附件");
                var agent=store.agent(required(body,"agent"));
                String device=text(agent.get("device_id"));
                attachments=images.validate(body.getOrDefault("images",List.of()),device);
                uploadedFiles=files.validate(body.getOrDefault("files",List.of()),device);
                if(attachments.size()+uploadedFiles.size()>8)throw new ApiException("每条消息最多 8 个附件，其中图片最多 4 张");
                double total=0;
                for(Object value:attachments)total+=number(object(value).get("size"));
                for(Object value:uploadedFiles)total+=number(object(value).get("size"));
                if(total>files.totalLimit(device))throw new ApiException(413,"附件总量超限：新版设备每条最大 2 GiB，旧版设备最大 32 MiB，请升级目标设备");
            }
            result=store.createJob(body,attachments,uploadedFiles);
        }
        else if(method.equals("POST")&&path.equals("/api/attachments/uploads"))result=files.initiate(body);
        else if(method.equals("POST")&&path.matches("/api/attachments/uploads/upl_[a-zA-Z0-9]+/complete"))result=files.complete(path.split("/")[4]);
        else if(method.equals("GET")&&path.matches("/api/attachments/att_[a-zA-Z0-9]+/url"))result=files.previewUrl(path.split("/")[3]);
        else if(method.equals("GET")&&path.matches("/api/attachments/att_[a-zA-Z0-9]+"))return files.preview(path.split("/")[3]);
        else if(method.equals("GET")&&path.matches("/api/device/attachments/att_[a-zA-Z0-9]+/url"))result=files.downloadUrl(path.split("/")[4],deviceId);
        else if(method.equals("POST")&&path.equals("/api/images/uploads"))result=images.initiate(body);
        else if(method.equals("POST")&&path.matches("/api/images/uploads/upl_[a-zA-Z0-9]+/complete"))result=images.complete(path.split("/")[4]);
        else if(method.equals("GET")&&path.matches("/api/images/img_[a-zA-Z0-9]+"))return images.preview(path.split("/")[3]);
        else if(method.equals("GET")&&path.matches("/api/images/img_[a-zA-Z0-9]+/url"))result=images.previewUrl(path.split("/")[3]);
        else if(method.equals("GET")&&path.matches("/api/device/images/img_[a-zA-Z0-9]+"))return images.download(path.split("/")[4],deviceId);
        else if (method.equals("GET") && path.matches("/api/jobs/[^/]+")) result=store.job(path.split("/")[3]);
        else if (method.equals("POST") && path.matches("/api/jobs/[^/]+/cancel")) result=store.cancel(path.split("/")[3]);
        else if (method.equals("POST") && path.matches("/api/jobs/[^/]+/approvals/[^/]+")) result=store.decideApproval(path.split("/")[3],path.split("/")[5],body);
        else if (method.equals("POST") && path.matches("/api/device/jobs/[^/]+/approvals")) result=store.requestApproval(deviceId,path.split("/")[4],body);
        else if (method.equals("GET") && path.matches("/api/device/jobs/[^/]+/approvals/[^/]+")) result=store.approval(path.split("/")[4],path.split("/")[6],deviceId);
        else if (method.equals("POST") && path.matches("/api/device/jobs/[^/]+/approvals/[^/]+/expire")) result=store.expireApproval(path.split("/")[4],path.split("/")[6],deviceId);
        else if (method.equals("POST") && path.equals("/api/device/poll")) result=store.poll(deviceId,body);
        else if (method.equals("POST") && path.equals("/api/files/watch")) result=store.fileStore.watches.subscribe(body);
        else if (method.equals("POST") && path.equals("/api/device/files/refresh")) result=store.fileStore.watches.refresh(deviceId,body);
        else if (method.equals("POST") && path.matches("/api/device/jobs/[^/]+/complete")) result=store.complete(deviceId,path.split("/")[4],body);
        else if (method.equals("GET") && path.equals("/api/files/cache")) result=map("file",store.fileStore.cached(required(map("device",request.getParameter("device")),"device"),required(map("path",request.getParameter("path")),"path")));
        else if (method.equals("GET") && path.matches("/api/files/[^/]+/url")) result=store.fileStore.url(path.split("/")[3]);
        else if (method.equals("GET") && path.matches("/api/file-preview/(file|att|img)_[a-zA-Z0-9]+")) result=store.fileStore.preview(path.split("/")[3]);
        else if (method.equals("POST") && path.matches("/api/device/jobs/[^/]+/file-upload")) result=store.fileStore.initiate(deviceId,path.split("/")[4],body);
        else if (method.equals("GET") && path.matches("/api/files/[^/]+")) {
            var file=store.fileStore.artifact(path.split("/")[3]);
            store.job(text(file.get("job_id")));
            String filename=URLEncoder.encode(text(file.get("name")),StandardCharsets.UTF_8).replace("+","%20");
            return ResponseEntity.ok().contentType(MediaType.APPLICATION_OCTET_STREAM).header("X-SHA256",text(file.get("sha256"))).header("Content-Disposition","attachment; filename*=UTF-8''"+filename).body(store.fileStore.read(file));
        } else throw new ApiException(404,"接口不存在");
        if(path.equals("/api/state")&&request.getParameter("file_watch")!=null)object(result).put("file_watch",store.fileStore.watches.status(request.getParameter("file_watch")));
        return ResponseEntity.ok(result);
    }
    @org.springframework.scheduling.annotation.Scheduled(fixedDelayString="${relay.files.cleanup-interval-ms:3600000}",initialDelayString="${relay.files.cleanup-initial-ms:60000}")
    void cleanFileCache() {
        synchronized(store) {
            try(Store.Transaction transaction=store.transaction()) {
                store.fileStore.cleanup(); transaction.commit();
            } catch(Exception e) { org.slf4j.LoggerFactory.getLogger(getClass()).warn("File cache cleanup postponed"); }
        }
    }
    @ExceptionHandler(ApiException.class)
    ResponseEntity<?> apiError(ApiException e) { return ResponseEntity.status(e.status).contentType(MediaType.APPLICATION_JSON).body(map("error",e.getMessage())); }
    @ExceptionHandler(Exception.class)
    ResponseEntity<?> internalError(Exception e) {
        org.slf4j.LoggerFactory.getLogger(getClass()).error("Request failed: {}",e.getClass().getSimpleName());
        return ResponseEntity.internalServerError().contentType(MediaType.APPLICATION_JSON).body(map("error","服务端内部错误"));
    }
}
