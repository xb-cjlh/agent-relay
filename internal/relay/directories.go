package relay

import (
	"encoding/json"
	"os"
	"path/filepath"
	"unicode/utf8"
)

func (t *Task) listDirectory() (M, error) {
	return t.listDirectoryPayload(obj(t.job["payload"]))
}

func (t *Task) listDirectoryPayload(payload M) (M, error) {
	path, err := accessiblePath(str(payload["path"]), "")
	if err != nil {
		return nil, err
	}
	path, err = filepath.EvalSymlinks(path)
	if err != nil {
		return nil, err
	}
	entries, err := os.ReadDir(path)
	if err != nil {
		return nil, err
	}
	includeFiles := yes(payload["include_files"])
	names, items := []string{}, []M{}
	result := M{"path": path, "parent": filepath.Dir(path), "entries": names, "next_cursor": ""}
	if includeFiles {
		result["entries"] = items
	}
	for _, entry := range entries {
		if t.ctx.Err() != nil {
			return M{"status": "cancelled"}, nil
		}
		name := entry.Name()
		if name <= str(payload["after"]) || !utf8.ValidString(name) {
			continue
		}
		directory := entry.IsDir()
		if entry.Type()&os.ModeSymlink != 0 {
			if info, err := os.Stat(filepath.Join(path, name)); err == nil {
				directory = info.IsDir()
			}
		}
		if !includeFiles && !directory {
			continue
		}
		if includeFiles {
			info, err := entry.Info()
			if entry.Type()&os.ModeSymlink != 0 {
				info, err = os.Stat(filepath.Join(path, name))
			}
			item := M{"name": name, "kind": "other"}
			if err == nil {
				kind := "other"
				if info.IsDir() {
					kind = "directory"
				} else if info.Mode().IsRegular() {
					kind = "file"
				}
				item = M{"name": name, "kind": kind, "size": info.Size(), "modified_at": info.ModTime().Unix()}
			}
			result["entries"] = append(items, item)
		} else {
			result["entries"] = append(names, name)
		}
		data, _ := json.Marshal(result)
		if len(names) >= 200 || len(data) > 48000 {
			if includeFiles {
				result["entries"] = items
			} else {
				result["entries"] = names
			}
			result["next_cursor"] = names[len(names)-1]
			break
		}
		names = append(names, name)
		if includeFiles {
			items = result["entries"].([]M)
		}
	}
	return M{"status": "succeeded", "directory": result}, nil
}
