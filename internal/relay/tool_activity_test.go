package relay

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func decoded(t *testing.T, value M) M {
	t.Helper()
	data, err := json.Marshal(value)
	if err != nil {
		t.Fatal(err)
	}
	var result M
	if err = json.Unmarshal(data, &result); err != nil {
		t.Fatal(err)
	}
	return result
}

func TestClaudeToolActivityStreamAndTranscript(t *testing.T) {
	l := toolLog{}
	l.claude(decoded(t, M{"type": "stream_event", "event": M{"type": "content_block_start", "index": 0, "content_block": M{"type": "tool_use", "id": "call-a", "name": "Bash"}}}), 1)
	l.claude(decoded(t, M{"type": "stream_event", "event": M{"type": "content_block_delta", "index": 0, "delta": M{"type": "input_json_delta", "partial_json": "{\"command\":\"go test ./...\"}"}}}), 2)
	l.claude(decoded(t, M{"type": "stream_event", "event": M{"type": "content_block_stop", "index": 0}}), 3)
	if len(l.entries) != 1 || l.entries[0]["input"] != "go test ./..." || l.entries[0]["status"] != "running" {
		t.Fatal(l.entries)
	}
	// The full assistant event uses the same tool ID, never a second log row.
	l.claude(decoded(t, M{"type": "assistant", "message": M{"content": []M{{"type": "thinking", "thinking": "private chain of thought"}, {"type": "tool_use", "id": "call-a", "name": "Bash", "input": M{"command": "go test ./..."}}}}}), 4)
	l.claude(decoded(t, M{"type": "user", "message": M{"content": []M{{"type": "tool_result", "tool_use_id": "call-a", "content": []M{{"type": "text", "text": "\x1b[32mPASS\x1b[0m"}}, "is_error": false}}}}), 5)
	if len(l.entries) != 1 || l.entries[0]["output"] != "PASS" || l.entries[0]["status"] != "succeeded" {
		t.Fatal(l.entries)
	}
	data, _ := json.Marshal(l.snapshot())
	if strings.Contains(string(data), "private chain") {
		t.Fatal("reasoning entered activity")
	}
	// Images, system metadata and sidechains never become output.
	l.claude(decoded(t, M{"type": "assistant", "isSidechain": true, "message": M{"content": []M{{"type": "tool_use", "id": "sub", "name": "Read"}}}}), 6)
	if len(l.entries) != 1 {
		t.Fatal("subagent transcript leaked")
	}
}

func TestCodexToolActivityStreamsAndBounds(t *testing.T) {
	l := toolLog{}
	l.codexItem(M{"id": "shell", "type": "commandExecution", "command": "go test ./..."}, false, 1)
	l.result("shell", "first\n", "", 2, true)
	snapshot := l.snapshot()
	l.result("shell", "second\n", "", 3, true)
	if snapshot[0]["output"] != "first\n" {
		t.Fatal("snapshot was mutated")
	}
	l.codexItem(M{"id": "shell", "type": "commandExecution", "aggregatedOutput": "first\nsecond\n", "exitCode": 1}, true, 4)
	if l.entries[0]["output"] != "first\nsecond\n" || l.entries[0]["status"] != "failed" {
		t.Fatal(l.entries)
	}
	for i := 0; i < 90; i++ {
		id := fmt.Sprint(i)
		l.start(id, "Bash", "fixture", float64(i+10))
		l.result(id, strings.Repeat("大", 10000)+"LAST", "succeeded", 100, false)
	}
	bytes, _ := json.Marshal(l.snapshot())
	if len(bytes) > 64000 || len(l.entries) > 60 || !strings.HasSuffix(str(l.entries[len(l.entries)-1]["output"]), "LAST") {
		t.Fatal("unbounded log or latest output lost")
	}
}

func TestToolActivityTaskConsumption(t *testing.T) {
	for _, kind := range []string{"codex", "claude"} {
		t.Run(kind, func(t *testing.T) {
			task := newTask(M{})
			defer task.cancel()
			var call, result M
			if kind == "claude" {
				call = M{"type": "assistant", "message": M{"content": []M{{"type": "tool_use", "id": "call", "name": "Read", "input": M{"file_path": "/tmp/report.md"}}}}}
				result = M{"type": "user", "message": M{"content": []M{{"type": "tool_result", "tool_use_id": "call", "content": "report content"}}}}
			} else {
				call = M{"type": "item.started", "item": M{"id": "call", "type": "command_execution", "command": "cat report.md"}}
				result = M{"type": "item.completed", "item": M{"id": "call", "type": "command_execution", "command": "cat report.md", "aggregated_output": "report content", "exit_code": 0}}
			}
			for _, e := range []M{call, result} {
				data, _ := json.Marshal(e)
				task.consume(data, kind)
			}
			if task.progress()["output"] != "" {
				t.Fatal("tool output became an assistant answer")
			}
			entries := task.progress()["tool_activity"].([]M)
			if len(entries) != 1 || entries[0]["status"] != "succeeded" || entries[0]["output"] != "report content" {
				t.Fatal(entries)
			}
		})
	}
}

func TestNativeToolActivityWithoutChatMessages(t *testing.T) {
	m, cwd, _ := fixtureMirror(t)
	path := filepath.Join(m.bases["codex"], "tools.jsonl")
	events := []M{{"type": "session_meta", "payload": M{"id": "tool-session", "cwd": cwd}},
		{"type": "response_item", "timestamp": "2026-12-15T00:00:00Z", "payload": M{"type": "function_call", "call_id": "call", "name": "exec_command", "arguments": "{\"cmd\":\"go test ./...\"}"}}}
	writeRecords(t, path, events)
	first := m.scan()[0]
	if len(arr(first["messages"])) != 0 || len(first["tool_activity"].([]M)) != 1 {
		t.Fatal(first)
	}
	m.acknowledge()
	data, _ := json.Marshal(M{"type": "response_item", "timestamp": "2026-12-15T00:00:01Z", "payload": M{"type": "function_call_output", "call_id": "call", "output": "PASS"}})
	f, err := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0600)
	if err != nil {
		t.Fatal(err)
	}
	f.Write(append(data, '\n'))
	f.Close()
	second := m.scan()[0]
	entry := second["tool_activity"].([]M)[0]
	if entry["status"] != "succeeded" || entry["output"] != "PASS" {
		t.Fatal(second)
	}
	if first["tool_activity"].([]M)[0]["status"] != "running" {
		t.Fatal("old sync snapshot mutated")
	}
}

func TestToolActivityNeverCollectsFileWriteBodies(t *testing.T) {
	if got := toolInput(M{"file_path": "/tmp/key.txt", "content": "sensitive file body"}); got != "/tmp/key.txt" {
		t.Fatal(got)
	}
	if got := toolInput(M{"secret": "credential", "image": "base64"}); got != "" {
		t.Fatal(got)
	}
}
