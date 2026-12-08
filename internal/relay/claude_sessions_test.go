package relay

import (
	"os"
	"path/filepath"
	"testing"
	"time"
)

func TestClaudeControlRecordsDoNotStartTurns(t *testing.T) {
	command := "<command-name>/model</command-name>\n<command-message>model</command-message><command-args></command-args>"
	for _, text := range []string{command, "<local-command-stdout>Set model to Opus\x1b[2m</local-command-stdout>", "<local-command-stderr>error</local-command-stderr>", "<local-command-caveat>local commands</local-command-caveat>"} {
		for _, busy := range []bool{false, true} {
			meta := M{"kind": "claude", "busy": busy, "updated_at": float64(1)}
			message := parseMessage(M{"type": "user", "message": M{"content": text}}, meta, 9)
			if message == nil || !yes(message["internal"]) || message["content"] != "" || yes(meta["busy"]) != busy || num(meta["updated_at"]) != 1 {
				t.Fatalf("control record changes turn: %v / %v", message, meta)
			}
		}
	}
	for _, text := range []string{"Explain this:\n" + command, "```xml\n" + command + "\n```", command + "\nWhat does it mean?", "<local-command-stdout>incomplete"} {
		meta := M{"kind": "claude", "busy": false}
		message := parseMessage(M{"type": "user", "message": M{"content": text}}, meta, 9)
		if message == nil || yes(message["internal"]) || message["content"] != text || !yes(meta["busy"]) {
			t.Fatalf("real prompt hidden: %v / %v", message, meta)
		}
	}
}

func TestClaudeInterruptionEndsTurnAndRetractsNativeNotice(t *testing.T) {
	for _, text := range []string{"[Request interrupted by user]", "[Request interrupted by user for tool use]"} {
		meta := M{"kind": "claude", "busy": true, "updated_at": float64(1)}
		message := parseMessage(M{"type": "user", "timestamp": "2026-11-29T03:07:32Z", "message": M{"content": []interface{}{M{"type": "text", "text": text}}}}, meta, 9)
		if message == nil || !yes(message["internal"]) || message["content"] != "" || yes(meta["busy"]) || num(meta["updated_at"]) != 1795921652 {
			t.Fatalf("interrupted turn still busy: %v / %v", message, meta)
		}
	}
	meta := M{"kind": "claude", "busy": true}
	parseMessage(M{"type": "user", "interruptedMessageId": "turn-id", "message": M{"content": "localized interrupt"}}, meta, 9)
	if yes(meta["busy"]) {
		t.Fatal("native interruption metadata ignored")
	}
}

func TestClaudeFileMaintenanceDoesNotAdvanceActivity(t *testing.T) {
	m, shared, _ := fixtureMirror(t)
	path := filepath.Join(m.bases["claude"], "project/session.jsonl")
	events := []M{
		{"type": "user", "sessionId": "claude-id", "cwd": shared, "uuid": "prompt", "timestamp": "2026-11-29T03:02:42Z", "message": M{"content": "Please review"}},
		{"type": "user", "uuid": "stop", "timestamp": "2026-11-29T03:07:32Z", "message": M{"content": "[Request interrupted by user]"}},
	}
	writeRecords(t, path, events)
	batch := m.scan()[0]
	if yes(batch["busy"]) || num(batch["updated_at"]) != 1795921652 {
		t.Fatalf("wrong initial activity: %v", batch)
	}
	m.acknowledge()
	events = append(events, M{"type": "ai-title", "sessionId": "claude-id", "aiTitle": "Review"}, M{"type": "file-history-snapshot"}, M{"type": "user", "uuid": "model", "timestamp": "2026-12-08T10:00:00Z", "message": M{"content": "<local-command-stdout>Set model to Opus</local-command-stdout>"}})
	writeRecords(t, path, events)
	batch = m.scan()[0]
	if yes(batch["busy"]) || num(batch["updated_at"]) != 1795921652 || batch["title"] != "Review" {
		t.Fatalf("maintenance changed activity: %v", batch)
	}
	m.acknowledge()
	future := time.Now().Add(time.Hour)
	if err := os.Chtimes(path, future, future); err != nil {
		t.Fatal(err)
	}
	for _, batch = range m.scan() {
		if yes(batch["busy"]) || num(batch["updated_at"]) != 1795921652 || len(arr(batch["messages"])) != 0 {
			t.Fatalf("touch changed activity: %v", batch)
		}
	}
}

func TestClaudeHistoryBatchingDoesNotPretendToExecute(t *testing.T) {
	m, shared, _ := fixtureMirror(t)
	events := []M{{"type": "user", "sessionId": "claude-id", "cwd": shared, "uuid": "0", "message": M{"content": "hi"}}}
	for i := 0; i < 201; i++ {
		events = append(events, M{"type": "assistant", "message": M{"content": "done", "stop_reason": "end_turn"}})
	}
	writeRecords(t, filepath.Join(m.bases["claude"], "batch.jsonl"), events)
	batch := m.scan()[0]
	if len(arr(batch["messages"])) != 200 || yes(batch["busy"]) {
		t.Fatal("unread history was reported as a running turn")
	}
}
