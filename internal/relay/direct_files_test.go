package relay

import (
	"crypto/hmac"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"testing"
	"time"
)

func directTicket(t *testing.T, device, token, path string, exp int64) string {
	t.Helper()
	value, _ := json.Marshal(M{"aud": "relay-direct-v1", "device": device, "path": path, "exp": exp})
	body := base64.RawURLEncoding.EncodeToString(value)
	mac := hmac.New(sha256.New, []byte(hash(token)))
	mac.Write([]byte(body))
	return "rd1." + body + "." + base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
}
func TestDirectFilesTLSGrantsAndUpdates(t *testing.T) {
	service, err := startDirectFiles("dev_fixture", "fixture-secret")
	if err != nil {
		t.Fatal(err)
	}
	defer service.close()
	roots := x509.NewCertPool()
	if !roots.AppendCertsFromPEM([]byte(service.certificate)) {
		t.Fatal("invalid certificate")
	}
	client := &http.Client{Transport: &http.Transport{TLSClientConfig: &tls.Config{RootCAs: roots, ServerName: "relay-direct.local", MinVersion: tls.VersionTLS12}}, Timeout: 3 * time.Second}
	path := filepath.Join(t.TempDir(), "sample.txt")
	os.WriteFile(path, []byte("first"), 0600)
	get := func(endpoint, ticket string) (int, []byte, http.Header) {
		t.Helper()
		req, _ := http.NewRequest("GET", fmt.Sprintf("https://127.0.0.1:%d%s", service.port, endpoint), nil)
		if ticket != "" {
			req.Header.Set("Authorization", "Bearer "+ticket)
		}
		response, err := client.Do(req)
		if err != nil {
			t.Fatal(err)
		}
		defer response.Body.Close()
		bytes, _ := io.ReadAll(response.Body)
		return response.StatusCode, bytes, response.Header
	}
	valid := directTicket(t, "dev_fixture", "fixture-secret", path, time.Now().Add(time.Minute).Unix())
	for _, ticket := range []string{"", directTicket(t, "other", "fixture-secret", path, time.Now().Add(time.Minute).Unix()), directTicket(t, "dev_fixture", "wrong", path, time.Now().Add(time.Minute).Unix()), directTicket(t, "dev_fixture", "fixture-secret", path, time.Now().Add(-time.Minute).Unix())} {
		code, _, _ := get("/v1/file", ticket)
		if code != 401 {
			t.Fatalf("invalid grant allowed: %d", code)
		}
	}
	code, body, headers := get("/v1/file", valid)
	if code != 200 || string(body) != "first" || headers.Get("X-Relay-SHA256") != hash("first") {
		t.Fatal("invalid file transfer")
	}
	_, before, _ := get("/v1/stat", valid)
	get("/v1/file", valid)
	_, same, _ := get("/v1/stat", valid)
	if string(before) != string(same) {
		t.Fatal("reading changed the content stamp")
	}
	os.WriteFile(path, []byte("updated"), 0600)
	_, after, _ := get("/v1/stat", valid)
	if string(before) == string(after) {
		t.Fatal("file change was not detected")
	}
	code, body, _ = get("/v1/file", valid)
	if code != 200 || string(body) != "updated" {
		t.Fatal("updated bytes missing")
	}
	code, _, _ = get("/v1/hello", "")
	if code != 200 {
		t.Fatal("discovery failed")
	}
}

// Opt-in subprocess fixture for the Rust/WebKit integration tests. Never starts
// from ordinary go test, and never uses a registered device or real secret.
func TestDirectFilesClientFixture(t *testing.T) {
	output := os.Getenv("RELAY_DIRECT_FIXTURE")
	if output == "" {
		t.Skip("cross-language fixture only")
	}
	service, err := startDirectFiles("dev_fixture", "fixture-secret")
	if err != nil {
		t.Fatal(err)
	}
	defer service.close()
	other, err := startDirectFiles("dev_other", "other-secret")
	if err != nil {
		t.Fatal(err)
	}
	wrong := other.certificate
	other.close()
	payload, _ := json.Marshal(M{"direct": service.capabilities(), "wrong_certificate": wrong})
	if err := os.WriteFile(output, payload, 0600); err != nil {
		t.Fatal(err)
	}
	deadline := time.Now().Add(90 * time.Second)
	for time.Now().Before(deadline) {
		if _, err := os.Stat(output + ".stop"); err == nil {
			return
		}
		time.Sleep(50 * time.Millisecond)
	}
	t.Fatal("client fixture was not stopped")
}
