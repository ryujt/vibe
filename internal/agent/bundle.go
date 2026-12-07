package agent

import (
	"bytes"
	"crypto/sha256"
	"embed"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"unicode/utf8"
)

//go:embed all:skills/project-guides skills/vibe-workflow
var assets embed.FS

type skill struct {
	ID      string            `json:"id"`
	Version string            `json:"version"`
	When    string            `json:"when"`
	Input   string            `json:"input"`
	Output  string            `json:"output"`
	Files   map[string]string `json:"files"`
}

var catalog = []skill{
	{ID: "project-guides", Version: "2", When: "설계 및 구현 가이드가 필요할 때", Input: "작업 목적과 설계 대상", Output: "선택한 가이드 기준에 맞는 산출물"},
	{ID: "vibe-workflow", Version: "2", When: "Vibe 프로젝트의 대화·문서·개발 작업", Input: "사용자 설명과 현재 상태", Output: "질문, 문서 또는 파일 수정안, 후속 행동 후보"},
}

var release = func() []skill {
	items := append([]skill(nil), catalog...)
	for i := range items {
		item := &items[i]
		item.Files = map[string]string{}
		prefix := "skills/" + item.ID + "/"
		err := fs.WalkDir(assets, strings.TrimSuffix(prefix, "/"), func(path string, entry fs.DirEntry, err error) error {
			if err != nil || entry.IsDir() {
				return err
			}
			b, err := assets.ReadFile(path)
			if err != nil {
				return err
			}
			hash := sha256.Sum256(b)
			item.Files[strings.TrimPrefix(path, prefix)] = hex.EncodeToString(hash[:])
			return nil
		})
		if err != nil || item.Files["SKILL.md"] == "" {
			panic("incomplete embedded skill " + item.ID)
		}
	}
	return items
}()

type bundle struct {
	instructions string
	resources    map[string]string
}

func loadBundle(dir string) (*bundle, error) {
	expected, _ := json.MarshalIndent(release, "", "  ")
	manifest, err := os.ReadFile(filepath.Join(dir, "manifest.json"))
	if err != nil || string(manifest) != string(expected) {
		return nil, fmt.Errorf("현재 버전의 스킬 두 개를 설치해 주세요")
	}
	loaded := &bundle{resources: map[string]string{}}
	var instructions strings.Builder
	var names []string
	for _, item := range release {
		for name, digest := range item.Files {
			path := filepath.Join(dir, item.ID, filepath.FromSlash(name))
			content, err := os.ReadFile(path)
			sum := sha256.Sum256(content)
			if err != nil || hex.EncodeToString(sum[:]) != digest {
				return nil, fmt.Errorf("%s 스킬의 %s 파일을 복구해 주세요", item.ID, name)
			}
			if name == "SKILL.md" {
				fmt.Fprintf(&instructions, "\n[%s | %s]\n%s\n", item.ID, item.When, content)
			} else if item.ID == "project-guides" && utf8.Valid(content) && !bytes.ContainsRune(content, 0) {
				loaded.resources[name] = string(content)
				names = append(names, name)
			}
		}
	}
	sort.Strings(names)
	fmt.Fprintf(&instructions, "\nBundled project-guides resources:\n%s\n", strings.Join(names, "\n"))
	loaded.instructions = instructions.String()
	return loaded, nil
}

func stageBundle(base string) (string, error) {
	dir, err := os.MkdirTemp(base, "bundle-")
	if err != nil {
		return "", err
	}
	keep := false
	defer func() {
		if !keep {
			_ = os.RemoveAll(dir)
		}
	}()
	for _, item := range release {
		for name := range item.Files {
			target := filepath.Join(dir, item.ID, filepath.FromSlash(name))
			if err := os.MkdirAll(filepath.Dir(target), 0700); err != nil {
				return "", err
			}
			content, err := assets.ReadFile("skills/" + item.ID + "/" + name)
			if err != nil {
				return "", err
			}
			if err := os.WriteFile(target, content, 0600); err != nil {
				return "", err
			}
		}
	}
	m, err := json.MarshalIndent(release, "", "  ")
	if err != nil {
		return "", err
	}
	if err = os.WriteFile(filepath.Join(dir, "manifest.json"), m, 0600); err != nil {
		return "", err
	}
	if _, err = loadBundle(dir); err != nil {
		return "", err
	}
	keep = true
	return filepath.Base(dir), nil
}
