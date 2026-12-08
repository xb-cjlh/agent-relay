package relay

import (
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/base64"
	"encoding/json"
	"encoding/pem"
	"errors"
	"fmt"
	"io"
	"math/big"
	"net"
	"net/http"
	"net/url"
	"os"
	"reflect"
	"strings"
	"syscall"
	"time"
)

// Direct files never upload to OSS. The server authorizes one path for five
// minutes; clients pin this instance's TLS certificate from authenticated state.
type directFiles struct {
	device, secret, certificate string
	port                        int
	server                      *http.Server
	slots                       chan struct{}
}

func startDirectFiles(device, token string) (*directFiles, error) {
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return nil, err
	}
	serial, err := rand.Int(rand.Reader, new(big.Int).Lsh(big.NewInt(1), 120))
	if err != nil {
		return nil, err
	}
	template := &x509.Certificate{SerialNumber: serial, Subject: pkix.Name{CommonName: "Relay direct files"}, DNSNames: []string{"relay-direct.local"}, NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().AddDate(1, 0, 0), BasicConstraintsValid: true, KeyUsage: x509.KeyUsageDigitalSignature, ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth}}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		return nil, err
	}
	cert := tls.Certificate{Certificate: [][]byte{der}, PrivateKey: key}
	listener, err := net.Listen("tcp4", "0.0.0.0:0")
	if err != nil {
		return nil, err
	}
	d := &directFiles{device: device, secret: hash(token), certificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: der})), port: listener.Addr().(*net.TCPAddr).Port, slots: make(chan struct{}, 8)}
	d.server = &http.Server{Handler: http.HandlerFunc(d.serve), ReadHeaderTimeout: 3 * time.Second, ReadTimeout: 5 * time.Second, WriteTimeout: 30 * time.Second, IdleTimeout: 30 * time.Second, MaxHeaderBytes: 8192}
	go d.server.Serve(tls.NewListener(listener, &tls.Config{Certificates: []tls.Certificate{cert}, MinVersion: tls.VersionTLS12}))
	return d, nil
}
func (d *directFiles) close() {
	ctx, cancel := context.WithTimeout(context.Background(), time.Second)
	defer cancel()
	_ = d.server.Shutdown(ctx)
}
func privateAddresses() []string {
	result := []string{}
	interfaces, _ := net.Interfaces()
	for _, iface := range interfaces {
		if iface.Flags&net.FlagUp == 0 || iface.Flags&net.FlagLoopback != 0 {
			continue
		}
		addresses, _ := iface.Addrs()
		for _, address := range addresses {
			ip, _, err := net.ParseCIDR(address.String())
			if err == nil && ip.To4() != nil && ip.IsPrivate() {
				result = append(result, ip.String())
			}
		}
	}
	return result
}
func (d *directFiles) capabilities() M {
	return M{"version": 1, "port": d.port, "addresses": privateAddresses(), "certificate": d.certificate}
}
func (d *directFiles) authorized(value string) (string, error) {
	parts := strings.Split(strings.TrimPrefix(value, "Bearer "), ".")
	if len(parts) != 3 || parts[0] != "rd1" || len(value) > 24000 {
		return "", errors.New("invalid ticket")
	}
	mac := hmac.New(sha256.New, []byte(d.secret))
	mac.Write([]byte(parts[1]))
	sig, err := base64.RawURLEncoding.DecodeString(parts[2])
	if err != nil || !hmac.Equal(sig, mac.Sum(nil)) {
		return "", errors.New("invalid ticket")
	}
	payload, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		return "", err
	}
	var claims struct {
		Device   string `json:"device"`
		Path     string `json:"path"`
		Audience string `json:"aud"`
		Expires  int64  `json:"exp"`
	}
	if json.Unmarshal(payload, &claims) != nil || claims.Device != d.device || claims.Audience != "relay-direct-v1" || claims.Expires <= time.Now().Unix() || claims.Expires > time.Now().Add(6*time.Minute).Unix() || claims.Path == "" {
		return "", errors.New("expired or invalid ticket")
	}
	return claims.Path, nil
}
func (d *directFiles) serve(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Cache-Control", "no-store")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	if r.Method != "GET" || r.Header.Get("Origin") != "" {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	if r.URL.Path == "/v1/hello" {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(M{"device": d.device, "version": 1})
		return
	}
	if r.URL.Path != "/v1/file" && r.URL.Path != "/v1/stat" {
		http.NotFound(w, r)
		return
	}
	path, err := d.authorized(r.Header.Get("Authorization"))
	if err != nil {
		http.Error(w, "unauthorized", http.StatusUnauthorized)
		return
	}
	select {
	case d.slots <- struct{}{}:
		defer func() { <-d.slots }()
	default:
		http.Error(w, "busy", http.StatusTooManyRequests)
		return
	}
	path, err = accessiblePath(path, "")
	if err != nil {
		http.Error(w, "file unavailable", http.StatusNotFound)
		return
	}
	f, err := os.OpenFile(path, os.O_RDONLY|syscall.O_NONBLOCK, 0)
	if err != nil {
		http.Error(w, "file unavailable", http.StatusNotFound)
		return
	}
	defer f.Close()
	info, err := f.Stat()
	if err != nil || !info.Mode().IsRegular() || info.Size() > MaxFile {
		http.Error(w, "not a supported file", http.StatusBadRequest)
		return
	}
	stamp := directStamp(path, info)
	if r.URL.Path == "/v1/stat" {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(M{"stamp": stamp, "size": info.Size()})
		return
	}
	bytes, err := io.ReadAll(io.LimitReader(f, MaxFile+1))
	if err != nil || len(bytes) > MaxFile {
		http.Error(w, "read failed", http.StatusBadRequest)
		return
	}
	after, err := f.Stat()
	if err != nil || stamp != directStamp(path, after) {
		http.Error(w, "file changed", http.StatusConflict)
		return
	}
	w.Header().Set("Content-Type", "application/octet-stream")
	w.Header().Set("Content-Length", fmt.Sprint(len(bytes)))
	w.Header().Set("Content-Disposition", "attachment; filename*=UTF-8''"+url.PathEscape(info.Name()))
	w.Header().Set("X-Relay-SHA256", hashBytes(bytes))
	w.Header().Set("X-Relay-Stamp", stamp)
	w.Header().Set("X-Relay-Name", url.PathEscape(info.Name()))
	_, _ = w.Write(bytes)
}

// Access time changes during reads and must never invalidate the content stamp.
func directStamp(path string, info os.FileInfo) string {
	identity := ""
	value := reflect.ValueOf(info.Sys())
	if value.Kind() == reflect.Ptr {
		value = value.Elem()
	}
	if value.IsValid() && value.Kind() == reflect.Struct {
		for _, field := range []string{"Dev", "Ino", "Ctim", "Ctimespec"} {
			if item := value.FieldByName(field); item.IsValid() {
				identity += fmt.Sprint(item.Interface()) + ":"
			}
		}
	}
	return hash(fmt.Sprintf("%s:%d:%d:%v:%s", path, info.Size(), info.ModTime().UnixNano(), info.Mode(), identity))
}
