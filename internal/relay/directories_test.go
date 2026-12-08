package relay

import (
	"fmt"
	"os"
	"path/filepath"
	"testing"
)

func TestDirectoryBrowserPaginationAndSymlinks(t *testing.T) {
	root := t.TempDir()
	for i := 0; i < 205; i++ {
		if err := os.Mkdir(filepath.Join(root, fmt.Sprintf("folder-%03d", i)), 0700); err != nil {
			t.Fatal(err)
		}
	}
	os.WriteFile(filepath.Join(root, "a-file"), []byte("not a directory"), 0600)
	os.Symlink(filepath.Join(root, "folder-000"), filepath.Join(root, "z-symlink"))
	task := newTask(M{"kind": "directory_list", "payload": M{"path": root}})
	go task.run(nil, false)
	waitTask(t, task)
	if task.result["status"] != "succeeded" {
		t.Fatal(task.result)
	}
	page := obj(task.result["directory"])
	names := page["entries"].([]string)
	if len(names) != 200 || names[0] != "folder-000" || str(page["next_cursor"]) != "folder-199" {
		t.Fatal(page)
	}
	task = newTask(M{"kind": "directory_list", "payload": M{"path": root, "after": page["next_cursor"]}})
	go task.run(nil, false)
	waitTask(t, task)
	last := obj(task.result["directory"])
	entries := last["entries"].([]string)
	if len(entries) != 6 || entries[5] != "z-symlink" || last["next_cursor"] != "" {
		t.Fatal(last)
	}
	missing := newTask(M{"kind": "directory_list", "payload": M{"path": filepath.Join(root, "missing")}})
	go missing.run(nil, false)
	waitTask(t, missing)
	if missing.result["status"] != "failed" {
		t.Fatal(missing.result)
	}
}

func TestDirectoryFilesAndAutomaticPreview(t *testing.T) {
	root := t.TempDir()
	os.Mkdir(filepath.Join(root, "folder"), 0700)
	os.WriteFile(filepath.Join(root, ".env"), []byte("test"), 0600)
	os.WriteFile(filepath.Join(root, "中文.md"), []byte("# hello"), 0600)
	os.Symlink(filepath.Join(root, "中文.md"), filepath.Join(root, "linked.md"))
	os.Symlink(filepath.Join(root, "absent"), filepath.Join(root, "broken"))
	task := newTask(M{"kind": "file_read", "payload": M{"path": root, "browse": true}})
	go task.run(nil, false)
	waitTask(t, task)
	if task.result["status"] != "succeeded" || task.result["file"] != nil {
		t.Fatal(task.result)
	}
	entries := obj(task.result["directory"])["entries"].([]M)
	if len(entries) != 5 {
		t.Fatal(entries)
	}
	byName := map[string]M{}
	for _, entry := range entries {
		byName[str(entry["name"])] = entry
	}
	if byName["folder"]["kind"] != "directory" || byName["linked.md"]["kind"] != "file" || byName["broken"]["kind"] != "other" || byName[".env"]["size"] != int64(4) {
		t.Fatal(byName)
	}
	// File download callers still receive a clear error for a directory.
	task = newTask(M{"kind": "file_read", "payload": M{"path": root}})
	go task.run(nil, false)
	waitTask(t, task)
	if task.result["status"] != "failed" {
		t.Fatal(task.result)
	}
	for i := 0; i < 205; i++ {
		os.WriteFile(filepath.Join(root, fmt.Sprintf("file-%03d", i)), nil, 0600)
	}
	after, count := "", 0
	for {
		task = newTask(M{"kind": "directory_list", "payload": M{"path": root, "include_files": true, "after": after}})
		go task.run(nil, false)
		waitTask(t, task)
		page := obj(task.result["directory"])
		items := page["entries"].([]M)
		for _, entry := range items {
			if str(entry["name"]) <= after {
				t.Fatal("Repeated pagination entry", entry)
			}
		}
		count += len(items)
		after = str(page["next_cursor"])
		if after == "" {
			break
		}
	}
	if count != 210 {
		t.Fatal(count)
	}
}
