package relay

import (
	"bufio"
	"encoding/json"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"time"
)

const initialBytes = 2 * 1024 * 1024

type trackedFile struct {
	meta                          M
	offset, mtime, size, released int64
	titles                        transcriptTitles
	tools                         toolLog
}
type Mirror struct {
	roots         []string
	bases         map[string]string
	files         map[string]*trackedFile
	pending       map[string]M
	lastDiscovery time.Time
	scoped        bool
	ignored       map[string]int64
	titleIndexes  map[string]*sessionTitleIndex
}

func newMirror(roots []string) *Mirror {
	codex := os.Getenv("CODEX_HOME")
	if codex == "" {
		codex = "~/.codex"
	}
	claude := os.Getenv("CLAUDE_CONFIG_DIR")
	if claude == "" {
		claude = "~/.claude"
	}
	return &Mirror{roots: roots, bases: map[string]string{"codex": filepath.Join(expand(codex), "sessions"), "claude": filepath.Join(expand(claude), "projects")}, files: map[string]*trackedFile{}, pending: map[string]M{}, ignored: map[string]int64{}, titleIndexes: map[string]*sessionTitleIndex{}}
}
func copyMap(m M) M {
	n := M{}
	for k, v := range m {
		n[k] = v
	}
	return n
}
func messageText(content interface{}) string {
	if s, ok := content.(string); ok {
		return s
	}
	var parts []string
	for _, v := range arr(content) {
		p := obj(v)
		kind := str(p["type"])
		if kind == "text" || kind == "input_text" || kind == "output_text" {
			parts = append(parts, str(p["text"]))
		}
	}
	return strings.Join(parts, "\n")
}
func timestamp(v interface{}, fallback float64) float64 {
	t, e := time.Parse(time.RFC3339Nano, str(v))
	if e != nil {
		return fallback
	}
	return float64(t.UnixNano()) / 1e9
}

// Legacy transcripts have no content-kind metadata. Recognize only complete
// runtime fragments; quoted instructions and messages with extra text survive.
func codexContextText(text string) bool {
	text = strings.TrimSpace(text)
	if text == "" {
		return false
	}
	for text != "" {
		if strings.HasPrefix(text, "# AGENTS.md instructions") {
			header, rest, ok := strings.Cut(text, "\n")
			if !ok || (header != "# AGENTS.md instructions" && !strings.HasPrefix(header, "# AGENTS.md instructions for ")) {
				return false
			}
			text = strings.TrimSpace(rest)
			if !strings.HasPrefix(text, "<INSTRUCTIONS>") {
				return false
			}
			end := strings.Index(text, "</INSTRUCTIONS>")
			if end < 0 {
				return false
			}
			text = strings.TrimSpace(text[end+len("</INSTRUCTIONS>"):])
			continue
		}
		matched := false
		for _, tag := range []string{"environment_context", "user_instructions", "permissions instructions"} {
			if !strings.HasPrefix(text, "<"+tag+">") {
				continue
			}
			closing := "</" + tag + ">"
			end := strings.Index(text, closing)
			if end < 0 {
				return false
			}
			text = strings.TrimSpace(text[end+len(closing):])
			matched = true
			break
		}
		if !matched {
			return false
		}
	}
	return true
}

func codexUserContent(payload M) (string, bool) {
	kinds := arr(obj(payload["internal_chat_message_metadata_passthrough"])["content_item_kinds"])
	content := arr(payload["content"])
	if len(kinds) > 0 && len(kinds) == len(content) {
		visible := []interface{}{}
		for i, kind := range kinds {
			switch str(kind) {
			case "agents_md.instructions", "environments.environment_context", "compaction.summary":
			default:
				visible = append(visible, content[i])
			}
		}
		return messageText(visible), len(visible) == 0
	}
	text := messageText(payload["content"])
	return text, codexContextText(text)
}
func (m *Mirror) metadata(path, kind string) M {
	f, e := os.Open(path)
	if e != nil {
		return nil
	}
	defer f.Close()
	reader := bufio.NewReaderSize(f, 512*1024)
	for i := 0; i < 80; i++ {
		line, _, e := reader.ReadLine()
		if e != nil {
			break
		}
		var event M
		if json.Unmarshal(line, &event) != nil {
			continue
		}
		meta := event
		if kind == "codex" {
			meta = obj(event["payload"])
		}
		if kind == "claude" && yes(event["isSidechain"]) {
			return nil
		}
		cwd := str(meta["cwd"])
		sid := str(meta["sessionId"])
		if kind == "codex" {
			sid = str(meta["id"])
			if sid == "" {
				sid = str(meta["session_id"])
			}
		}
		if cwd == "" || sid == "" {
			continue
		}
		dir, e := filepath.Abs(expand(cwd))
		if e != nil {
			return nil
		}
		if resolved, e := filepath.EvalSymlinks(dir); e == nil {
			dir = resolved
		}
		if m.scoped {
			if _, e = virtualDiscoveryPath(dir, m.roots); e != nil {
				return nil
			}
		}
		result := M{"session_id": sid, "kind": kind, "cwd": dir, "name": head(filepath.Base(dir), 40) + " · " + head(sid, 8), "busy": false, "updated_at": float64(0)}
		m.controls(result)
		return result
	}
	return nil
}
func (m *Mirror) controls(meta M) {
	meta["controllable"] = false
	meta["control_reason"] = "cwd_missing"
	info, err := os.Stat(str(meta["cwd"]))
	if err != nil || !info.IsDir() {
		meta["control_reason"] = "cwd_missing"
		return
	}
	meta["controllable"] = true
	meta["control_reason"] = ""
}
func (m *Mirror) scan() []M {
	if time.Since(m.lastDiscovery) >= 5*time.Second {
		m.lastDiscovery = time.Now()
		m.loadTitleIndex(filepath.Join(filepath.Dir(m.bases["codex"]), "session_index.jsonl"), "codex")
		for kind, base := range m.bases {
			type candidate struct {
				path  string
				mtime int64
			}
			paths := []candidate{}
			filepath.WalkDir(base, func(path string, d fs.DirEntry, e error) error {
				if e != nil {
					return nil
				}
				if d.IsDir() {
					if d.Name() == "subagents" {
						return filepath.SkipDir
					}
					return nil
				}
				if kind == "claude" && d.Name() == "sessions-index.json" {
					m.loadTitleIndex(path, kind)
					return nil
				}
				if !strings.HasSuffix(path, ".jsonl") {
					return nil
				}
				info, e := d.Info()
				if e == nil {
					paths = append(paths, candidate{path, info.ModTime().UnixNano()})
				}
				return nil
			})
			sort.Slice(paths, func(i, j int) bool { return paths[i].mtime > paths[j].mtime })
			attempts := 0
			for _, p := range paths {
				if m.files[p.path] != nil {
					continue
				}
				if stamp, ok := m.ignored[p.path]; ok && stamp == p.mtime {
					continue
				}
				if attempts >= 100 {
					break
				}
				attempts++
				if meta := m.metadata(p.path, kind); meta != nil {
					m.files[p.path] = &trackedFile{meta: meta, mtime: -1, size: -1, released: -1}
				} else {
					m.ignored[p.path] = p.mtime
				}
			}
		}
	}
	titleBudget := 2 * 1024 * 1024
	for path, tracked := range m.files {
		size := 0
		for _, batch := range m.pending {
			for _, v := range arr(batch["messages"]) {
				size += len(str(obj(v)["content"]))
			}
		}
		if len(m.pending) >= 50 || size >= 2*1024*1024 {
			break
		}
		stat, e := os.Stat(path)
		if e != nil {
			continue
		}
		previousControl, previousReason := tracked.meta["controllable"], tracked.meta["control_reason"]
		m.controls(tracked.meta)
		previousTitle := str(tracked.meta["title"])
		m.readSessionTitle(path, tracked, stat, &titleBudget)
		if tracked.meta["controllable"] != previousControl || tracked.meta["control_reason"] != previousReason || str(tracked.meta["title"]) != previousTitle {
			key := str(tracked.meta["kind"]) + ":" + str(tracked.meta["session_id"])
			batch := m.pending[key]
			if batch == nil {
				batch = M{"messages": []interface{}{}}
				m.pending[key] = batch
			}
			for k, v := range tracked.meta {
				batch[k] = v
			}
		}
		if stat.ModTime().UnixNano() == tracked.mtime && stat.Size() == tracked.size {
			continue
		}
		m.readChanges(path, tracked, stat)
	}
	result := []M{}
	for _, batch := range m.pending {
		result = append(result, batch)
	}
	return result
}
func (m *Mirror) readChanges(path string, t *trackedFile, stat os.FileInfo) {
	f, e := os.Open(path)
	if e != nil {
		return
	}
	defer f.Close()
	meta := t.meta
	key := str(meta["kind"]) + ":" + str(meta["session_id"])
	batch := m.pending[key]
	if batch == nil {
		batch = copyMap(meta)
		batch["messages"] = []interface{}{}
		m.pending[key] = batch
	}
	offset := t.offset
	if offset > stat.Size() {
		offset = 0
	}
	if offset == 0 && stat.Size() > initialBytes {
		offset = stat.Size() - initialBytes
		f.Seek(offset, io.SeekStart)
		r := bufio.NewReader(f)
		skip, _ := r.ReadBytes('\n')
		offset += int64(len(skip))
	}
	f.Seek(offset, io.SeekStart)
	reader := bufio.NewReaderSize(f, 64*1024)
	messages := arr(batch["messages"])
	contentSize := 0
	for _, v := range messages {
		contentSize += len(str(obj(v)["content"]))
	}
	for len(messages) < 200 && contentSize < 256*1024 {
		start := offset
		var line []byte
		oversized := false
		complete := false
		for {
			chunk, err := reader.ReadSlice('\n')
			offset += int64(len(chunk))
			if len(line)+len(chunk) > 1024*1024 {
				oversized = true
				line = nil
			}
			if !oversized {
				line = append(line, chunk...)
			}
			if err == nil {
				complete = true
				break
			}
			if err == bufio.ErrBufferFull {
				continue
			}
			break
		}
		if !complete {
			offset = start
			break
		}
		if oversized {
			continue
		}
		var event M
		if json.Unmarshal(line, &event) != nil {
			continue
		}
		at := timestamp(event["timestamp"], float64(stat.ModTime().UnixNano())/1e9)
		if meta["kind"] == "claude" {
			t.tools.claude(event, at)
		} else {
			t.tools.codexNative(event, at)
		}
		msg := parseMessage(event, meta, float64(stat.ModTime().UnixNano())/1e9)
		if msg == nil {
			continue
		}
		source := str(event["uuid"])
		if source == "" {
			source = strconv.FormatInt(start, 10)
		}
		msg["id"] = "native_" + hash(key + ":" + source)[:32]
		messages = append(messages, msg)
		contentSize += len(str(msg["content"]))
	}
	t.offset = offset
	t.mtime = -1
	if offset == stat.Size() {
		t.mtime = stat.ModTime().UnixNano()
	}
	t.size = stat.Size()
	if t.released == stat.ModTime().UnixNano() {
		meta["busy"] = false
	}
	for k, v := range meta {
		batch[k] = v
	}
	batch["messages"] = messages
	batch["tool_activity"] = t.tools.snapshot()
}

// Transcript mtime also changes for title/configuration/snapshot writes. Only
// conversation events count as activity, including an explicit interruption.
func sessionActivity(meta, event M, fallback float64) {
	stamp := timestamp(event["timestamp"], fallback)
	if stamp > num(meta["updated_at"]) {
		meta["updated_at"] = stamp
	}
}

func claudeInterrupted(text string) bool {
	switch strings.TrimSpace(text) {
	case "[Request interrupted by user]", "[Request interrupted by user for tool use]":
		return true
	}
	return false
}

// Match complete native control records only. Quoted examples and prompts
// containing extra text must remain visible.
func claudeLocalCommand(text string) bool {
	text = strings.TrimSpace(text)
	if text == "" {
		return false
	}
	for text != "" {
		matched := false
		for _, tag := range []string{"local-command-caveat", "local-command-stdout", "local-command-stderr", "command-name", "command-message", "command-args"} {
			if !strings.HasPrefix(text, "<"+tag+">") {
				continue
			}
			closing := "</" + tag + ">"
			end := strings.Index(text, closing)
			if end < 0 {
				return false
			}
			text = strings.TrimSpace(text[end+len(closing):])
			matched = true
			break
		}
		if !matched {
			return false
		}
	}
	return true
}

func parseMessage(event, meta M, fallback float64) M {
	role, text := "", ""
	// Compaction output can look exactly like a final assistant answer. Keep
	// only its stable ID/classification so a prior sync can also be retracted.
	if yes(obj(event["metadata"])["compaction_output"]) || yes(event["isCompactSummary"]) {
		role = str(event["type"])
		if meta["kind"] == "codex" {
			role = str(obj(event["payload"])["role"])
		}
		if role == "user" || role == "assistant" {
			return M{"role": role, "content": "", "internal": true, "created_at": timestamp(event["timestamp"], fallback)}
		}
		return nil
	}
	if meta["kind"] == "codex" {
		p := obj(event["payload"])
		if event["type"] == "event_msg" {
			switch p["type"] {
			case "task_started":
				meta["busy"] = true
				sessionActivity(meta, event, fallback)
			case "task_complete", "task_cancelled", "turn_aborted":
				meta["busy"] = false
				sessionActivity(meta, event, fallback)
			}
		}
		if event["type"] == "response_item" && p["type"] == "message" {
			role = str(p["role"])
			text = messageText(p["content"])
			if p["phase"] == "analysis" {
				return nil
			}
			if role == "user" {
				var internal bool
				text, internal = codexUserContent(p)
				if internal {
					return M{"role": role, "content": "", "internal": true, "created_at": timestamp(event["timestamp"], fallback)}
				}
			}
		}
	} else {
		if yes(event["isSidechain"]) {
			return nil
		}
		message := obj(event["message"])
		if event["type"] == "user" || event["type"] == "assistant" {
			role = str(event["type"])
			text = messageText(message["content"])
			if role == "user" && (str(event["interruptedMessageId"]) != "" || claudeInterrupted(text)) {
				meta["busy"] = false
				sessionActivity(meta, event, fallback)
				return M{"role": role, "content": "", "internal": true, "created_at": timestamp(event["timestamp"], fallback)}
			}
			if yes(event["isMeta"]) || (role == "user" && claudeLocalCommand(text)) {
				return M{"role": role, "content": "", "internal": true, "created_at": timestamp(event["timestamp"], fallback)}
			}
			if role == "user" && text != "" {
				meta["busy"] = true
			}
			if role == "assistant" {
				switch message["stop_reason"] {
				case "end_turn", "stop_sequence", "max_tokens":
					meta["busy"] = false
				}
			}
		}
		if event["type"] == "system" && event["subtype"] == "turn_duration" {
			meta["busy"] = false
			sessionActivity(meta, event, fallback)
		}
	}
	if (role != "user" && role != "assistant") || strings.TrimSpace(text) == "" {
		return nil
	}
	sessionActivity(meta, event, fallback)
	return M{"role": role, "content": tail(text, MaxOutput), "internal": false, "created_at": timestamp(event["timestamp"], fallback)}
}
func (m *Mirror) acknowledge() { m.pending = map[string]M{} }
func (m *Mirror) release(kind, sid string) {
	for path, t := range m.files {
		if t.meta["kind"] != kind || t.meta["session_id"] != sid {
			continue
		}
		stat, e := os.Stat(path)
		if e != nil {
			continue
		}
		t.released = stat.ModTime().UnixNano()
		t.meta["busy"] = false
		key := kind + ":" + sid
		batch := m.pending[key]
		if batch == nil {
			batch = M{"messages": []interface{}{}}
			m.pending[key] = batch
		}
		for k, v := range t.meta {
			batch[k] = v
		}
	}
}
