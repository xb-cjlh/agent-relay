package relay

import (
	"bytes"
	"context"
	"encoding/json"
	"os"
	"strings"
	"testing"
	"time"
)

func TestNativeModelCatalogProtocols(t *testing.T) {
	for _, kind := range []string{"codex", "claude"} {
		t.Run(kind, func(t *testing.T) {
			var input, output bytes.Buffer
			emit := func(m M) { json.NewEncoder(&output).Encode(m) }
			if kind == "codex" {
				emit(M{"id": 1, "result": M{}})
				emit(M{"method": "unrelated/notification"})
				emit(M{"id": 2, "result": M{"data": []M{{"model": "provider/model-v1", "displayName": "Model One"}, {"model": "hidden", "hidden": true}}, "nextCursor": "second"}})
				emit(M{"id": 3, "result": M{"data": []M{{"model": "provider/model-v1"}, {"model": "model-v2", "displayName": "Model Two"}, {"model": "--invalid"}}}})
			} else {
				emit(M{"type": "control_response", "response": M{"request_id": "other"}})
				emit(M{"type": "control_response", "response": M{"request_id": "relay_models", "subtype": "success", "response": M{"models": []M{{"value": "default"}, {"value": "opus", "displayName": "Custom"}, {"value": "sonnet", "displayName": "Custom"}}}}})
			}
			models, err := readModelCatalog(kind, &input, &output)
			if err != nil || len(models) != 2 {
				t.Fatal(models, err)
			}
			if kind == "codex" {
				if models[0]["id"] != "provider/model-v1" || !strings.Contains(input.String(), `"cursor":"second"`) {
					t.Fatal(models, input.String())
				}
			} else if models[0]["name"] == models[1]["name"] {
				t.Fatal("lost custom endpoint aliases", models)
			}
			if strings.Contains(input.String(), "turn/start") || strings.Contains(input.String(), `"type":"user"`) {
				t.Fatal("discovery sent a paid turn")
			}
		})
	}
	var input bytes.Buffer
	if _, err := readModelCatalog("claude", &input, strings.NewReader(`{"type":"control_response","response":{"request_id":"relay_models","subtype":"error"}}`)); err == nil {
		t.Fatal("accepted failed initialization")
	}
}

func TestExplicitModelsReachAllCLIPaths(t *testing.T) {
	for _, kind := range []string{"codex", "claude"} {
		for _, session := range []string{"", "existing-thread"} {
			for _, mode := range []string{"device", "ask", "full"} {
				args := commandFor(M{"kind": kind, "session_id": session}, true, mode, "provider/model-v2[1m]")
				joined := strings.Join(args, " ")
				if !strings.Contains(joined, "--model provider/model-v2[1m]") {
					t.Fatal(kind, session, mode, args)
				}
				if strings.Contains(strings.Join(commandFor(M{"kind": kind}, true, mode), " "), "--model") {
					t.Fatal("overrode native default")
				}
			}
		}
	}
}

func TestModelSelectionWithRealNativeCatalogs(t *testing.T) {
	if os.Getenv("RELAY_MODELS_TEST") != "1" {
		t.Skip("set RELAY_MODELS_TEST=1 to discover native models without sending a turn")
	}
	for _, kind := range []string{"codex", "claude"} {
		ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
		models, err := discoverModels(ctx, kind)
		cancel()
		if err != nil || len(models) == 0 {
			t.Fatal(kind, err)
		}
		t.Logf("%s returned %d models", kind, len(models))
	}
}
