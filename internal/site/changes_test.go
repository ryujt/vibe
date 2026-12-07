package site

import (
	"errors"
	"os"
	"path/filepath"
	"testing"
)

func TestApplyAndReceiptFailTogether(t *testing.T) {
	data, dir := t.TempDir(), t.TempDir()
	src := Snapshot{}
	changes := []Change{{"index.html", "<p>ok</p>"}, {"assets/app.js", "let ready=true"}}
	err := Apply(data, "p", dir, "c", "r", src, changes, func() error { return errors.New("storage unavailable") })
	if err == nil {
		t.Fatal("failed receipt accepted")
	}
	got, err := Read(dir)
	if err != nil || len(got) != 0 {
		t.Fatal(got, err)
	}
	if err = Apply(data, "p", dir, "c", "r", src, changes, func() error { return nil }); err != nil {
		t.Fatal(err)
	}
	if err = Apply(data, "p", dir, "c", "r", src, changes, func() error { return nil }); err == nil {
		t.Fatal("stale change accepted")
	}
}
func TestProposalPaths(t *testing.T) {
	for _, name := range []string{"../x.html", "a/../../x.js", ".git/x.html", "docs/test.html", "/tmp/test.js", "subdir\\escape.js", "package.json"} {
		if Editable(name) {
			t.Fatal(name)
		}
	}
	dir := t.TempDir()
	if err := os.Mkdir(filepath.Join(dir, "docs"), 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(filepath.Join(dir, "docs"), filepath.Join(dir, "assets")); err != nil {
		t.Skip(err)
	}
	err := Apply(t.TempDir(), "p", dir, "c", "r", Snapshot{}, []Change{{"assets/no.js", "//"}}, func() error { return nil })
	if err == nil {
		t.Fatal("symlink to private directory accepted")
	}
}
