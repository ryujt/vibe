// Package site builds static web projects from a bounded snapshot of public assets.
package site

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"sort"
	"strings"
)

const maxSite = 32 << 20
const MaxText = 256 << 10

type Snapshot map[string][]byte

func public(name string) bool {
	switch strings.ToLower(path.Ext(name)) {
	case ".html", ".css", ".js", ".mjs", ".svg", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".woff", ".woff2", ".avif", ".wasm", ".webmanifest":
		return true
	}
	return false
}
func Editable(name string) bool {
	if !fs.ValidPath(name) || strings.ContainsAny(name, "\\:\x00") || len(name) > 240 {
		return false
	}
	for _, segment := range strings.Split(name, "/") {
		if excluded(segment) {
			return false
		}
	}
	switch path.Ext(name) {
	case ".html", ".css", ".js", ".mjs":
		return true
	}
	return false
}
func excluded(name string) bool {
	return strings.HasPrefix(name, ".") || name == "node_modules" || name == "docs" || name == "dist" || name == "vendor"
}

func Read(dir string) (Snapshot, error) {
	root, err := os.OpenRoot(dir)
	if err != nil {
		return nil, err
	}
	defer root.Close()
	files := Snapshot{}
	total := 0
	err = fs.WalkDir(root.FS(), ".", func(name string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if name == "." {
			return nil
		}
		if excluded(d.Name()) {
			if d.IsDir() {
				return fs.SkipDir
			}
			return nil
		}
		if d.IsDir() || !d.Type().IsRegular() || !public(name) {
			return nil
		}
		if len(files) >= 2048 {
			return errors.New("웹 파일 수가 2048개를 넘습니다")
		}
		f, err := root.Open(name)
		if err != nil {
			return err
		}
		defer f.Close()
		data, err := io.ReadAll(io.LimitReader(f, int64(maxSite-total+1)))
		if err != nil {
			return err
		}
		total += len(data)
		if total > maxSite {
			return errors.New("웹 파일 크기 합계가 32 MiB를 넘습니다")
		}
		files[name] = data
		return nil
	})
	return files, err
}
func (s Snapshot) Names() []string {
	names := make([]string, 0, len(s))
	for n := range s {
		names = append(names, n)
	}
	sort.Strings(names)
	return names
}
func (s Snapshot) Digest() string {
	h := sha256.New()
	for _, n := range s.Names() {
		fmt.Fprintf(h, "%d:%s:%d:", len(n), n, len(s[n]))
		h.Write(s[n])
	}
	return hex.EncodeToString(h.Sum(nil))
}
func atomic(root *os.Root, name string, data []byte) error {
	parent := filepath.Dir(name)
	if err := root.MkdirAll(parent, 0700); err != nil {
		return err
	}
	temp := filepath.Join(parent, ".vibe-"+randomID())
	f, err := root.OpenFile(temp, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600)
	if err != nil {
		return err
	}
	defer root.Remove(temp)
	_, err = f.Write(data)
	if err == nil {
		err = f.Sync()
	}
	closeErr := f.Close()
	if err != nil {
		return err
	}
	if closeErr != nil {
		return closeErr
	}
	return root.Rename(temp, name)
}
