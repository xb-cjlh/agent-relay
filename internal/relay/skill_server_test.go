package relay

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestInstalledSkillKeepsItsServerAndRequiresExplicitReplacement(t *testing.T) {
	root := t.TempDir()
	args := []string{"install", "--path", root}
	first := "https://first.example.com"
	if err := installSkill(args, first); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(root, "agent-bridge", "SKILL.md")
	content, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(content), first) || strings.Contains(string(content), "https://relay.chaojibot.com") {
		t.Fatal("installed skill has the wrong server")
	}
	if err := installSkill(args, first); err != nil {
		t.Fatal(err)
	}
	if err := installSkill(args, "https://second.example.com"); err == nil {
		t.Fatal("server changed without explicit replacement")
	}
	if err := installSkill(append(args, "--force"), "https://second.example.com"); err != nil {
		t.Fatal(err)
	}
	backups, err := filepath.Glob(path + ".backup-*")
	if err != nil || len(backups) != 1 {
		t.Fatal("missing previous skill backup")
	}
	saved, _ := os.ReadFile(backups[0])
	if string(saved) != string(content) {
		t.Fatal("wrong backup")
	}
}
