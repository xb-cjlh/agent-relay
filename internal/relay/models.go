package relay

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"io"
	"os"
	"os/exec"
	"regexp"
	"strings"
	"sync"
	"syscall"
	"time"
)

var modelID = regexp.MustCompile(`^[a-zA-Z0-9][a-zA-Z0-9._:/\[\]-]{0,199}$`)

// Discover the native pickers without creating a thread or sending a model turn.
// Refresh off the heartbeat path, retaining the last successful catalog on error.
type modelCatalog struct {
	mu     sync.Mutex
	models M
}

func startModelCatalog(ctx context.Context) *modelCatalog {
	c := &modelCatalog{models: M{}}
	for _, kind := range []string{"codex", "claude"} {
		go func(kind string) {
			for ctx.Err() == nil {
				probe, cancel := context.WithTimeout(ctx, 12*time.Second)
				models, err := discoverModels(probe, kind)
				cancel()
				delay := time.Minute
				if err == nil {
					c.mu.Lock()
					c.models[kind] = models
					c.mu.Unlock()
					delay = 10 * time.Minute
				}
				timer := time.NewTimer(delay)
				select {
				case <-ctx.Done():
					timer.Stop()
					return
				case <-timer.C:
				}
			}
		}(kind)
	}
	return c
}

func (c *modelCatalog) snapshot() M {
	c.mu.Lock()
	defer c.mu.Unlock()
	result := M{}
	for kind, models := range c.models {
		result[kind] = models
	}
	return result
}

func discoverModels(ctx context.Context, kind string) ([]M, error) {
	args := []string{"app-server"}
	if kind == "claude" {
		args = []string{"-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"}
	}
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	cmd := exec.Command(kind, args...)
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	for _, env := range os.Environ() {
		if !strings.HasPrefix(env, "AM_TOKEN=") && !strings.HasPrefix(env, "AM_DEVICE_TOKEN=") {
			cmd.Env = append(cmd.Env, env)
		}
	}
	input, err := cmd.StdinPipe()
	if err != nil {
		return nil, err
	}
	output, err := cmd.StdoutPipe()
	if err != nil {
		input.Close()
		return nil, err
	}
	cmd.Stderr = io.Discard
	if err = cmd.Start(); err != nil {
		input.Close()
		output.Close()
		return nil, err
	}
	stopped := make(chan struct{})
	go func() {
		select {
		case <-ctx.Done():
			syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
		case <-stopped:
		}
	}()
	defer func() {
		close(stopped)
		input.Close()
		syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
		cmd.Wait()
	}()
	return readModelCatalog(kind, input, output)
}

func readModelCatalog(kind string, input io.Writer, output io.Reader) ([]M, error) {
	encoder := json.NewEncoder(input)
	scanner := bufio.NewScanner(output)
	scanner.Buffer(make([]byte, 4096), 1024*1024)
	read := func(match func(M) bool) (M, error) {
		for scanner.Scan() {
			var message M
			if json.Unmarshal(scanner.Bytes(), &message) == nil && match(message) {
				return message, nil
			}
		}
		return nil, errors.New("模型列表未响应")
	}
	var entries []interface{}
	if kind == "claude" {
		if err := encoder.Encode(M{"type": "control_request", "request_id": "relay_models", "request": M{"subtype": "initialize"}}); err != nil {
			return nil, err
		}
		message, err := read(func(m M) bool {
			return m["type"] == "control_response" && obj(m["response"])["request_id"] == "relay_models"
		})
		if err != nil {
			return nil, err
		}
		response := obj(message["response"])
		if response["subtype"] != "success" {
			return nil, errors.New("无法读取 Claude 模型")
		}
		entries = arr(obj(response["response"])["models"])
	} else {
		if err := encoder.Encode(M{"id": 1, "method": "initialize", "params": M{"clientInfo": M{"name": "relay_models", "version": Version}}}); err != nil {
			return nil, err
		}
		message, err := read(func(m M) bool { return num(m["id"]) == 1 })
		if err != nil {
			return nil, err
		}
		if message["error"] != nil {
			return nil, errors.New("无法读取 Codex 模型")
		}
		if err = encoder.Encode(M{"method": "initialized", "params": M{}}); err != nil {
			return nil, err
		}
		cursor := ""
		for page := 0; page < 10; page++ {
			id := page + 2
			params := M{"limit": 100}
			if cursor != "" {
				params["cursor"] = cursor
			}
			if err = encoder.Encode(M{"id": id, "method": "model/list", "params": params}); err != nil {
				return nil, err
			}
			message, err = read(func(m M) bool { return num(m["id"]) == float64(id) })
			if err != nil {
				return nil, err
			}
			if message["error"] != nil {
				return nil, errors.New("无法读取 Codex 模型")
			}
			reply := obj(message["result"])
			entries = append(entries, arr(reply["data"])...)
			next := str(reply["nextCursor"])
			if next == "" || next == cursor {
				break
			}
			cursor = next
		}
	}
	models, seen := []M{}, map[string]bool{}
	for _, entry := range entries {
		value := obj(entry)
		id := str(value["model"])
		if kind == "claude" {
			id = str(value["value"])
		}
		if !modelID.MatchString(id) || seen[id] || yes(value["hidden"]) || id == "default" {
			continue
		}
		name := str(value["displayName"])
		if name == "" {
			name = id
		}
		// Custom Claude endpoints may map several aliases to the same label.
		if kind == "claude" && name != id {
			name += " · " + id
		}
		models = append(models, M{"id": id, "name": head(name, 200)})
		seen[id] = true
		if len(models) == 100 {
			break
		}
	}
	if len(models) == 0 {
		return nil, errors.New("没有可选择的模型")
	}
	return models, nil
}
