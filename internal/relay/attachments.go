package relay

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"math"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"time"
)

var attachmentID = regexp.MustCompile(`^att_[a-zA-Z0-9]+$`)
var attachmentDigest = regexp.MustCompile(`^[a-f0-9]{64}$`)

const MaxAttachment = 1024 * 1024 * 1024
const maxAttachmentTotal = 2 * int64(MaxAttachment)

func verifyAttachment(path string, size int64, digest string) bool {
	info, err := os.Lstat(path)
	if err != nil || !info.Mode().IsRegular() || info.Size() != size {
		return false
	}
	f, err := os.Open(path)
	if err != nil {
		return false
	}
	defer f.Close()
	h := sha256.New()
	n, err := io.CopyBuffer(h, io.LimitReader(f, size+1), make([]byte, 128*1024))
	return err == nil && n == size && hex.EncodeToString(h.Sum(nil)) == digest
}

// Stream immutable OSS attachments to a private temporary file. No body-sized
// allocation, credential forwarding, redirect following or partial final file.
func streamAttachment(ctx context.Context, grant M, path string, size int64, digest string) error {
	u, err := url.Parse(str(grant["url"]))
	if err != nil || u.User != nil || u.Host == "" || (u.Scheme != "https" && !(u.Scheme == "http" && (u.Hostname() == "127.0.0.1" || u.Hostname() == "localhost"))) {
		return errors.New("附件存储地址无效")
	}
	req, err := http.NewRequestWithContext(ctx, "GET", u.String(), nil)
	if err != nil {
		return errors.New("无法创建附件请求")
	}
	client := http.Client{Timeout: 2 * time.Hour, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	response, err := client.Do(req)
	if err != nil {
		return errors.New("附件存储连接失败，请重试")
	}
	defer response.Body.Close()
	if response.StatusCode != http.StatusOK {
		return errors.New("附件下载失败，请重试")
	}
	if response.ContentLength >= 0 && response.ContentLength != size {
		return errors.New("附件大小校验失败")
	}
	f, err := os.CreateTemp(filepath.Dir(path), ".relay-attachment-*")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	defer f.Close()
	h := sha256.New()
	n, err := io.CopyBuffer(io.MultiWriter(f, h), io.LimitReader(response.Body, size+1), make([]byte, 128*1024))
	if err != nil {
		return errors.New("附件下载中断，请重试")
	}
	if err = ctx.Err(); err != nil {
		return err
	}
	if n != size || hex.EncodeToString(h.Sum(nil)) != digest {
		return errors.New("附件大小或 SHA-256 校验失败")
	}
	if err = f.Sync(); err != nil {
		return err
	}
	if err = f.Close(); err != nil {
		return err
	}
	return os.Rename(f.Name(), path)
}

func (t *Task) downloadAttachment(id, path string, size int64, digest string) error {
	if err := t.ctx.Err(); err != nil {
		return err
	}
	if verifyAttachment(path, size, digest) {
		return nil
	}
	var err error
	for attempt := 0; attempt < 3; attempt++ {
		if err = t.ctx.Err(); err != nil {
			return err
		}
		var raw []byte
		raw, _, err = t.client.requestContext(t.ctx, "GET", "/api/device/attachments/"+id+"/url", nil)
		if err == nil {
			var grant M
			if json.Unmarshal(raw, &grant) != nil {
				return errors.New("附件下载凭证无效")
			}
			err = streamAttachment(t.ctx, grant, path, size, digest)
		}
		if err == nil {
			return nil
		}
		if attempt < 2 {
			select {
			case <-t.ctx.Done():
				return t.ctx.Err()
			case <-time.After(time.Duration(attempt+1) * time.Second):
			}
		}
	}
	return err
}

func (t *Task) prepareInputs() error {
	if err := t.prepareImages(); err != nil {
		return err
	}
	return t.prepareAttachments()
}

func (t *Task) prepareAttachments() error {
	files := arr(obj(t.job["payload"])["files"])
	if len(files) == 0 {
		return nil
	}
	if len(files)+len(t.images) > 8 || t.client == nil || t.attachmentDir == "" {
		return errors.New("附件任务缺少设备连接或存储目录，或附件数量超限")
	}
	dir, err := filepath.Abs(t.attachmentDir)
	if err != nil {
		return err
	}
	total := int64(0)
	for _, img := range t.images {
		total += int64(img.size)
	}
	for _, value := range files {
		meta := obj(value)
		id, name := str(meta["id"]), str(meta["name"])
		if !attachmentID.MatchString(id) || name == "" || name == "." || name == ".." || strings.ContainsAny(name, "/\\\x00\r\n") || len(name) > 200 {
			return errors.New("附件 ID 或名称无效")
		}
		sizeValue, digest := num(meta["size"]), str(meta["sha256"])
		if math.IsNaN(sizeValue) || math.IsInf(sizeValue, 0) || sizeValue < 0 || sizeValue > MaxAttachment || math.Trunc(sizeValue) != sizeValue || !attachmentDigest.MatchString(digest) {
			return errors.New("附件大小或 SHA-256 无效（单文件最大 1 GiB）")
		}
		size := int64(sizeValue)
		total += size
		if total > maxAttachmentTotal {
			return errors.New("每条消息的附件合计最大 2 GiB")
		}
		// Each immutable upload has its own directory; equal filenames cannot collide.
		for _, folder := range []string{dir, filepath.Join(dir, id)} {
			if err = os.MkdirAll(folder, 0700); err != nil {
				return err
			}
			info, statErr := os.Lstat(folder)
			if statErr != nil || !info.IsDir() || info.Mode()&os.ModeSymlink != 0 {
				return errors.New("附件存储目录无效")
			}
		}
		path := filepath.Join(dir, id, name)
		if err = t.downloadAttachment(id, path, size, digest); err != nil {
			return err
		}
		t.attachments = append(t.attachments, M{"id": id, "name": name, "path": path})
	}
	return nil
}

func (t *Task) agentPrompt() string {
	prompt := str(obj(t.job["payload"])["prompt"])
	if len(t.attachments) == 0 {
		return prompt
	}
	manifest, _ := json.Marshal(t.attachments)
	return prompt + "\n\n[Relay attachments]\n" + string(manifest) + "\n[/Relay attachments]"
}
