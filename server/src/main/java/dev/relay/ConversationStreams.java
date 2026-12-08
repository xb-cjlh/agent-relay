package dev.relay;

import com.fasterxml.jackson.databind.JsonNode;
import jakarta.annotation.PreDestroy;
import jakarta.servlet.http.HttpServletRequest;
import org.springframework.http.*;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter;
import java.util.*;
import java.util.concurrent.*;
import static dev.relay.Values.*;

/** Shared authenticated message/state snapshots, bounded replay, and subscription queues. */
@Component
final class ConversationStreams {
    private final Store store;
    private final AuthService auth;
    private final Map<FeedKey,Feed> feeds=new ConcurrentHashMap<>();
    private final ThreadPoolExecutor writers=new ThreadPoolExecutor(2,4,30,TimeUnit.SECONDS,new ArrayBlockingQueue<>(128),r->{
        Thread thread=new Thread(r,"relay-sse-writer");thread.setDaemon(true);return thread;
    });
    ConversationStreams(Store store,AuthService auth) {this.store=store;this.auth=auth;}
    record Access(String owner,String key,String sessionHash) {
        boolean valid(Store store) {
            return key!=null ? !store.rows("SELECT id FROM agent_keys WHERE id=? AND user_id=? AND expires_at>? AND revoked_at IS NULL",key,owner,now()).isEmpty()
                : !store.rows("SELECT user_id FROM auth_sessions WHERE token_hash=? AND user_id=? AND expires_at>?",sessionHash,owner,now()).isEmpty();
        }
    }
    record Frame(String event,String id,String data) {int bytes(){return data.length()*2;}}
    record StateQuery(String device,String query,String through,String selected,String organization,String directoryDevice,String cwd,String watch) {
        static StateQuery from(HttpServletRequest request) {
            return new StateQuery(request.getParameter("device"),request.getParameter("q"),request.getParameter("through"),request.getParameter("selected"),
                request.getParameter("organization"),request.getParameter("directory_device"),request.getParameter("cwd"),request.getParameter("file_watch"));
        }
        JsonNode read(Store store) {
            var state=store.snapshot(true,device,query,through,selected,"directory".equals(organization),directoryDevice,cwd,"favorites".equals(organization));
            if(watch!=null)state.put("file_watch",store.fileStore.watches.status(watch));
            return StateDelta.normalize(store.json.valueToTree(state));
        }
    }
    record FeedKey(String owner,String agent,StateQuery state) {}
    final class Feed {
        final String owner,agent,epoch=UUID.randomUUID().toString();final StateQuery state;
        final Set<Subscriber> subscribers=ConcurrentHashMap.newKeySet();
        final Deque<Frame> replay=new ArrayDeque<>();
        JsonNode snapshot;long sequence,idleSince;int replayBytes;
        Feed(FeedKey key) {owner=key.owner();agent=key.agent();state=key.state();}
        JsonNode read() {return state!=null ? state.read(store):store.json.valueToTree(store.conversation(agent,null,Integer.MAX_VALUE));}
        JsonNode initial() {
            if(state==null)return ConversationDelta.recent(snapshot);
            var result=(com.fasterxml.jackson.databind.node.ObjectNode)snapshot.deepCopy();
            result.set("cache_revisions",CacheSync.revisions(snapshot));return result;
        }
        void refresh() throws Exception {
            JsonNode next;
            synchronized(store) {
                try(Store.Transaction tx=store.transaction()) {
                    store.owner(owner);store.reconcile();next=read();tx.commit();
                } finally {store.clearOwner();}
            }
            if(snapshot==null)snapshot=next;else update(next);
        }
        String cursor(){return epoch+":"+sequence;}
        void update(JsonNode next) {
            JsonNode delta=state!=null ? StateDelta.between(snapshot,next):ConversationDelta.between(snapshot,next);snapshot=next;
            if(delta==null)return;
            Frame frame=new Frame("delta",epoch+":"+(++sequence),store.encode(delta));
            replay.add(frame);replayBytes+=frame.bytes();
            while(replay.size()>128||replayBytes>4*1024*1024)replayBytes-=replay.removeFirst().bytes();
            for(Subscriber subscriber:subscribers)subscriber.offer(frame,false);
        }
        boolean resume(Subscriber subscriber,String cursor) {
            if(cursor==null||!cursor.startsWith(epoch+":"))return false;
            long requested;
            try{requested=Long.parseLong(cursor.substring(epoch.length()+1));}catch(NumberFormatException e){return false;}
            if(requested<0||requested>sequence)return false;
            if(requested<sequence&&(replay.isEmpty()||requested<Long.parseLong(replay.getFirst().id().substring(epoch.length()+1))-1))return false;
            var pending=replay.stream().filter(frame->Long.parseLong(frame.id().substring(epoch.length()+1))>requested).toList();
            if(pending.size()>16||pending.stream().mapToInt(Frame::bytes).sum()>2*1024*1024)return false;
            for(Frame frame:pending)subscriber.offer(frame,false);
            return true;
        }
    }
    final class Subscriber {
        final Feed feed;final Access access;final SseEmitter emitter=new SseEmitter(25*60*1000L);
        final Deque<Frame> queue=new ArrayDeque<>();
        boolean writing;volatile boolean closed,ending;int queuedBytes;long lastHeartbeat=System.currentTimeMillis();
        Subscriber(Feed feed,Access access) {
            this.feed=feed;this.access=access;
            emitter.onCompletion(this::close);emitter.onTimeout(this::close);emitter.onError(error->close());
        }
        synchronized void offer(Frame frame,boolean finish) {
            if(closed||ending)return;
            // A stalled tab cannot retain unbounded message history or stall another tab.
            if(queue.size()>=32||(!queue.isEmpty()&&queuedBytes+frame.bytes()>4*1024*1024)){close();return;}
            queue.add(frame);queuedBytes+=frame.bytes();ending=finish;
            if(!writing) {
                writing=true;
                try{writers.execute(this::drain);}catch(RejectedExecutionException e){close();}
            }
        }
        void drain() {
            try {
                while(true) {
                    Frame frame;
                    synchronized(this) {
                        if(closed)return;
                        frame=queue.poll();
                        if(frame==null){writing=false;if(ending)close();return;}
                        queuedBytes-=frame.bytes();
                    }
                    if(frame.event()==null)emitter.send(SseEmitter.event().comment("keepalive").reconnectTime(1500));
                    else emitter.send(SseEmitter.event().name(frame.event()).id(frame.id()).data(frame.data(),MediaType.APPLICATION_JSON));
                }
            } catch(Exception e){close();}
        }
        synchronized void close() {
            if(closed)return;closed=true;queue.clear();queuedBytes=0;feed.subscribers.remove(this);
            // Completing a response can wait for a blocked socket writer. Keep it off
            // the scheduler and Store lock, just like sending frames.
            try{writers.execute(emitter::complete);}catch(RejectedExecutionException ignored){/* Servlet timeout also releases it. */}
        }
    }
    ResponseEntity<SseEmitter> open(HttpServletRequest request,String ref) throws Exception {
        return open(request,ref,null);
    }
    ResponseEntity<SseEmitter> state(HttpServletRequest request) throws Exception {
        return open(request,null,StateQuery.from(request));
    }
    private Access access(HttpServletRequest request) throws Exception {
        synchronized(store) {
            try(Store.Transaction tx=store.transaction()) {
                var identity=auth.authenticate(request);
                if(identity==null)throw new ApiException(401,"请登录，或使用有效的 SK");
                var access=new Access(identity.userId(),identity.keyId(),identity.keyId()==null?hash(auth.cookie(request)):null);
                tx.commit();return access;
            }
        }
    }
    private String agent(Access access,String ref) throws Exception {
        synchronized(store) {
            try(Store.Transaction tx=store.transaction()) {
                store.owner(access.owner());String id=text(store.agent(ref).get("id"));tx.commit();return id;
            } finally {store.clearOwner();}
        }
    }
    Object sync(HttpServletRequest request,String ref,JsonNode known) throws Exception {
        auth.csrf(request);
        if(!known.isObject()||known.toString().length()>1024*1024)throw new ApiException(400,"缓存版本参数无效");
        Access access=access(request);
        FeedKey key=new FeedKey(access.owner(),ref==null?null:agent(access,ref),ref==null?StateQuery.from(request):null);
        synchronized(this) {
            while(true) {
                Feed feed=feeds.computeIfAbsent(key,Feed::new);
                synchronized(feed) {
                    if(feeds.get(key)!=feed)continue;
                    feed.refresh();feed.idleSince=System.currentTimeMillis();
                    var result=ref==null ? CacheSync.state(feed.snapshot,known):CacheSync.conversation(feed.snapshot,known);
                    result.put("cursor",feed.cursor());return result;
                }
            }
        }
    }
    private ResponseEntity<SseEmitter> open(HttpServletRequest request,String ref,StateQuery state) throws Exception {
        Access access=access(request);String agent=state==null ? agent(access,ref):null;
        Subscriber subscriber;
        synchronized(this) {
            long count=feeds.values().stream().filter(feed->feed.owner.equals(access.owner())).mapToLong(feed->feed.subscribers.size()).sum();
            if(count>=32||feeds.values().stream().mapToLong(feed->feed.subscribers.size()).sum()>=128)throw new ApiException(429,"同时打开的会话过多，请关闭其他页面后重试");
            FeedKey key=new FeedKey(access.owner(),agent,state);
            while(true) {
            Feed feed=feeds.computeIfAbsent(key,Feed::new);
            synchronized(feed) {
                // The scheduler may have evicted an idle feed before this lock.
                if(feeds.get(key)!=feed)continue;
                subscriber=new Subscriber(feed,access);
                // Refresh an idle feed before replay; connected feeds are updated by tick().
                if(feed.subscribers.isEmpty())feed.refresh();
                feed.subscribers.add(subscriber);feed.idleSince=0;
                String cursor=request.getHeader("Last-Event-ID");if(cursor==null)cursor=request.getParameter("cursor");
                if(!feed.resume(subscriber,cursor)) {
                    if("1".equals(request.getParameter("cached")))subscriber.offer(new Frame("reset",null,"{}"),true);
                    else subscriber.offer(new Frame("snapshot",feed.cursor(),store.encode(feed.initial())),false);
                }
                if("1".equals(request.getParameter("cached")))subscriber.offer(new Frame("ready",feed.cursor(),"{}"),false);
                subscriber.offer(new Frame(null,null,""),false);
                break;
            }
            }
        }
        return ResponseEntity.ok().contentType(MediaType.TEXT_EVENT_STREAM).header("Cache-Control","no-store")
            .header("X-Accel-Buffering","no").body(subscriber.emitter);
    }
    @Scheduled(fixedDelay=1000)
    void tick() {
        for(var entry:feeds.entrySet()) {
            Feed feed=entry.getValue();
            synchronized(feed) {
                if(feed.subscribers.isEmpty()) {
                    if(feed.idleSince==0)feed.idleSince=System.currentTimeMillis();
                    if(System.currentTimeMillis()-feed.idleSince>90000)feeds.remove(entry.getKey(),feed);
                    continue;
                }
                try {
                    JsonNode next=null;
                    List<Subscriber> denied=new ArrayList<>();
                    synchronized(store) {
                        try(Store.Transaction tx=store.transaction()) {
                            for(Subscriber subscriber:feed.subscribers)if(!subscriber.access.valid(store))
                                denied.add(subscriber);
                            store.owner(feed.owner);
                            if(feed.subscribers.stream().anyMatch(subscriber->!subscriber.ending&&!subscriber.closed&&!denied.contains(subscriber))) {
                                store.reconcile();
                                next=feed.read();
                                tx.commit();
                            } else tx.commit();
                        } finally {store.clearOwner();}
                    }
                    for(Subscriber subscriber:denied)subscriber.offer(new Frame("access-denied",null,"{\"status\":401}"),true);
                    if(next!=null)feed.update(next);
                    long time=System.currentTimeMillis();
                    for(Subscriber subscriber:feed.subscribers)if(time-subscriber.lastHeartbeat>=15000) {
                        subscriber.lastHeartbeat=time;subscriber.offer(new Frame(null,null,""),false);
                    }
                } catch(Exception e) {
                    // A reconnect obtains a fresh authorized snapshot after a transient DB failure.
                    for(Subscriber subscriber:feed.subscribers)subscriber.close();
                }
            }
        }
    }
    @PreDestroy void shutdown() {
        for(Feed feed:feeds.values())for(Subscriber subscriber:feed.subscribers)subscriber.close();
        writers.shutdownNow();feeds.clear();
    }
}
