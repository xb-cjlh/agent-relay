package relay

import (
	"encoding/json"
	"regexp"
	"strings"
	"unicode"
)

const maxToolEntries = 60

var terminalEscape = regexp.MustCompile(`\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-_])`)

// A bounded, presentation-only projection. Never forward raw protocol events,
// reasoning blocks, image data or complete file-write payloads to the activity UI.
type toolLog struct {
	entries []M
	blocks  map[int]string
	inputs  map[int]string
}

func toolText(text string, limit int) string {
	text = terminalEscape.ReplaceAllString(text, "")
	text = strings.Map(func(r rune) rune {
		if unicode.IsControl(r) && r != '\n' && r != '\t' {
			return -1
		}
		return r
	}, text)
	return head(text, limit)
}

func toolInput(value interface{}) string {
	if text, ok := value.(string); ok {
		var decoded interface{}
		if json.Unmarshal([]byte(text), &decoded) == nil {
			return toolInput(decoded)
		}
		return toolText(text, 1500)
	}
	m := obj(value)
	for _, key := range []string{"command", "cmd", "file_path", "path", "pattern", "query", "url", "code", "description"} {
		if text := str(m[key]); text != "" {
			return toolText(text, 1500)
		}
	}
	// Only field names for arbitrary MCP input: arguments may contain a large
	// document or binary content and are unnecessary to identify an operation.
	if len(m) > 0 {
		return ""
	}
	return ""
}

func (l *toolLog) find(id string) M {
	for _, entry := range l.entries {
		if entry["id"] == id {
			return entry
		}
	}
	return nil
}

func (l *toolLog) start(id, name, input string, at float64) M {
	if id == "" || name == "" {
		return nil
	}
	entry := l.find(id)
	if entry == nil {
		entry = M{"id": toolText(id, 200), "name": toolText(name, 120), "input": "", "output": "", "status": "running", "started_at": at, "updated_at": at}
		l.entries = append(l.entries, entry)
		if len(l.entries) > maxToolEntries {
			l.entries = l.entries[len(l.entries)-maxToolEntries:]
		}
	}
	if input != "" && input != entry["input"] {
		entry["input"] = toolText(input, 1500)
		entry["updated_at"] = at
	}
	return entry
}

func (l *toolLog) result(id, output, status string, at float64, appendOutput bool) {
	entry := l.find(id)
	if entry == nil {
		return // A result without its call may belong to the truncated history.
	}
	if appendOutput {
		output = str(entry["output"]) + output
	}
	if output != "" {
		entry["output"] = tail(toolText(tail(output, 8000), 8000), 4000)
	}
	if status != "" {
		entry["status"] = status
	}
	entry["updated_at"] = at
}

func (l *toolLog) finish(status string, at float64) {
	for _, entry := range l.entries {
		if entry["status"] == "running" {
			entry["status"], entry["updated_at"] = status, at
		}
	}
}

func (l *toolLog) snapshot() []M {
	result := make([]M, len(l.entries))
	for i, entry := range l.entries {
		result[i] = copyMap(entry)
	}
	// Bound the encoded payload as well as the number of calls and text lengths.
	for len(result) > 0 {
		data, _ := json.Marshal(result)
		if len(data) <= 64000 {
			break
		}
		result = result[1:]
	}
	return result
}

func (l *toolLog) claude(event M, at float64) {
	if yes(event["isSidechain"]) || yes(event["isMeta"]) || yes(event["isCompactSummary"]) {
		return
	}
	switch event["type"] {
	case "stream_event":
		e := obj(event["event"])
		index := int(num(e["index"]))
		switch e["type"] {
		case "content_block_start":
			block := obj(e["content_block"])
			if block["type"] != "tool_use" {
				return
			}
			if l.blocks == nil {
				l.blocks, l.inputs = map[int]string{}, map[int]string{}
			}
			l.blocks[index], l.inputs[index] = str(block["id"]), ""
			l.start(str(block["id"]), str(block["name"]), toolInput(block["input"]), at)
		case "content_block_delta":
			if id := l.blocks[index]; id != "" && obj(e["delta"])["type"] == "input_json_delta" {
				value := l.inputs[index] + str(obj(e["delta"])["partial_json"])
				if len(value) <= 64000 {
					l.inputs[index] = value
				}
			}
		case "content_block_stop":
			if entry := l.find(l.blocks[index]); entry != nil {
				entry["input"] = toolInput(l.inputs[index])
			}
			delete(l.blocks, index)
			delete(l.inputs, index)
		}
	case "assistant":
		for _, raw := range arr(obj(event["message"])["content"]) {
			block := obj(raw)
			if block["type"] == "tool_use" {
				l.start(str(block["id"]), str(block["name"]), toolInput(block["input"]), at)
			}
		}
		if stop := str(obj(event["message"])["stop_reason"]); stop == "end_turn" || stop == "stop_sequence" {
			l.finish("succeeded", at)
		}
	case "user":
		for _, raw := range arr(obj(event["message"])["content"]) {
			block := obj(raw)
			if block["type"] == "tool_result" {
				status := "succeeded"
				if yes(block["is_error"]) {
					status = "failed"
				}
				l.result(str(block["tool_use_id"]), messageText(block["content"]), status, at, false)
			}
		}
		if str(event["interruptedMessageId"]) != "" || claudeInterrupted(messageText(obj(event["message"])["content"])) {
			l.finish("cancelled", at)
		}
	case "tool_progress":
		l.start(str(event["tool_use_id"]), str(event["tool_name"]), "", at)
	case "result":
		status := "succeeded"
		if yes(event["is_error"]) {
			status = "failed"
		}
		l.finish(status, at)
	case "system":
		if event["subtype"] == "turn_duration" {
			l.finish("succeeded", at)
		}
	}
}

func (l *toolLog) codexItem(item M, completed bool, at float64) {
	id, kind := str(item["id"]), str(item["type"])
	name, input := "", ""
	switch kind {
	case "commandExecution", "command_execution":
		name, input = "Shell", str(item["command"])
	case "fileChange", "file_change":
		name = "Edit"
		paths := []string{}
		for _, raw := range arr(item["changes"]) {
			paths = append(paths, str(obj(raw)["path"]))
		}
		input = strings.Join(paths, "\n")
	case "mcpToolCall", "mcp_tool_call":
		name = str(item["server"]) + "/" + str(item["tool"])
		input = toolInput(item["arguments"])
	case "webSearch", "web_search":
		name, input = "WebSearch", str(item["query"])
	default:
		return
	}
	if l.start(id, name, input, at) == nil {
		return
	}
	output := str(item["aggregatedOutput"])
	if output == "" {
		output = str(item["aggregated_output"])
	}
	if output == "" {
		output = messageText(obj(item["result"])["content"])
	}
	status := ""
	if completed {
		status = "succeeded"
		if item["status"] == "failed" || item["status"] == "declined" || (item["exitCode"] != nil && num(item["exitCode"]) != 0) || (item["exit_code"] != nil && num(item["exit_code"]) != 0) {
			status = "failed"
		}
		if item["error"] != nil && output == "" {
			output = str(obj(item["error"])["message"])
			status = "failed"
		}
	}
	l.result(id, output, status, at, false)
}

func (l *toolLog) codexNative(event M, at float64) {
	if yes(obj(event["metadata"])["compaction_output"]) {
		return
	}
	p := obj(event["payload"])
	if event["type"] == "response_item" {
		switch p["type"] {
		case "function_call", "custom_tool_call":
			input := p["arguments"]
			if input == nil {
				input = p["input"]
			}
			l.start(str(p["call_id"]), str(p["name"]), toolInput(input), at)
		case "function_call_output", "custom_tool_call_output":
			output := str(p["output"])
			if output == "" {
				output = messageText(p["output"])
			}
			l.result(str(p["call_id"]), output, "succeeded", at, false)
		}
	}
	if event["type"] == "event_msg" {
		switch p["type"] {
		case "task_complete":
			l.finish("succeeded", at)
		case "task_cancelled", "turn_aborted":
			l.finish("cancelled", at)
		}
	}
}
